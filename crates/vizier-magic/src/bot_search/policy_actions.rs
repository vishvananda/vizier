//! Typed omissions for the explicitly incomplete prototype policy.

use std::collections::BTreeSet;

use crate::{
    HypotheticalPosition, SimulationAction, SimulationActionKind, SimulationBasicPaymentOptions,
    SimulationError,
};

pub(super) fn omissions(
    position: &HypotheticalPosition,
    actions: &[SimulationAction],
    own_targets: bool,
) -> Result<BTreeSet<SimulationAction>, SimulationError> {
    let mut omitted = BTreeSet::new();
    if actions
        .iter()
        .any(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
        && let Some(options) = position.basic_payment_options(actions)?
    {
        // One production metadata query owns both grouping and remaining cost.
        // An unclassified source is absent from these groups and stays offered.
        omitted.extend(payment_omissions(options));
    }
    if actions
        .iter()
        .filter(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
        .take(2)
        .count()
        == 2
    {
        let mut seen = BTreeSet::new();
        for fact in position.cast_source_facts(actions)? {
            // Copies can differ in knowledge/history. This is heuristic pruning,
            // not a claim that their complete private states are interchangeable.
            if !seen.insert(fact.definition) {
                omitted.insert(fact.action);
            }
        }
    }
    if !own_targets
        && actions
            .iter()
            .filter(|action| matches!(action.kind, SimulationActionKind::ChooseTarget(_)))
            .take(2)
            .count()
            == 2
    {
        let facts = position.target_player_facts(actions)?;
        let actor = position.actor();
        if facts.iter().any(|fact| fact.player != actor) {
            // Current closed profiles target with damage or counters. Preserve
            // the original list if only own targets are offered.
            omitted.extend(
                facts
                    .into_iter()
                    .filter(|fact| fact.player == actor)
                    .map(|fact| fact.action),
            );
        }
    }
    Ok(omitted)
}

fn payment_omissions(options: SimulationBasicPaymentOptions) -> BTreeSet<SimulationAction> {
    let mut omitted = BTreeSet::new();
    for group in options.groups {
        let needed = options.remaining.iter().any(|requirement| {
            requirement.amount > 0 && requirement.kind.can_be_paid_by(group.output)
        });
        // Groups are already in canonical exact-action order. Keep one source
        // only while its fixed output matches a remaining requirement.
        omitted.extend(group.actions.into_iter().skip(usize::from(needed)));
    }
    omitted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ManaKind;
    use crate::{
        AnalysisHandle, SimulationBasicPaymentGroup, VisibleManaRequirement,
        VisibleManaRequirementKind as Requirement,
    };
    use vizier_core::PlayerId;

    #[test]
    fn prototype_policy_payment_omissions_preserve_unclassified_sources() {
        let source = |handle| SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::PaySource {
                source: AnalysisHandle(handle),
                ordinal: 0,
                mana: None,
                accepted: None,
                sacrifice: None,
                counters_removed: None,
            },
        };
        let blue = source(1);
        let red = source(2);
        let unclassified = source(3);
        for remaining in [
            vec![VisibleManaRequirement {
                kind: Requirement::Blue,
                amount: 1,
            }],
            Vec::new(),
        ] {
            let complete = remaining.is_empty();
            let omitted = payment_omissions(SimulationBasicPaymentOptions {
                remaining,
                groups: vec![
                    SimulationBasicPaymentGroup {
                        actions: vec![blue.clone()],
                        output: ManaKind::Blue,
                    },
                    SimulationBasicPaymentGroup {
                        actions: vec![red.clone()],
                        output: ManaKind::Red,
                    },
                ],
            });
            assert_eq!(omitted.contains(&blue), complete);
            assert!(omitted.contains(&red));
            assert!(!omitted.contains(&unclassified));
        }
    }
}
