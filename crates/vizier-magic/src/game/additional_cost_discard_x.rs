//! "Discard X cards" and "blight X" (rules 107.3a, 601.2b and 701.68). The
//! announced X fixes the number of cards or counters before a cost is paid.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{AdditionalCostDefinition, MagicEngine, PlayerId, StackChoices};
use crate::game::in_flight::InFlightSubject;

/// Puts the announced number of discards in place of the printed X. `None`
/// while X is not announced.
pub(in crate::game) fn expand(
    costs: &mut Vec<AdditionalCostDefinition>,
    choices: &StackChoices,
) -> Option<()> {
    if let [AdditionalCostDefinition::BlightX] = costs.as_slice() {
        let value = choices.variables.get(&crate::state::VariableId(0))?.get();
        let counters = u16::try_from(value).ok()?;
        // Zero counters need no creature.
        *costs = if counters > 0 {
            vec![AdditionalCostDefinition::Blight(counters)]
        } else {
            Vec::new()
        };
        return Some(());
    }
    let [AdditionalCostDefinition::DiscardXCards(permanent_type)] = costs.as_slice() else {
        return Some(());
    };
    let permanent_type = *permanent_type;
    let value = choices.variables.get(&crate::state::VariableId(0))?.get();
    let count = u16::try_from(value).ok()?;
    *costs = match permanent_type {
        Some(permanent_type) if count > 0 => {
            vec![AdditionalCostDefinition::DiscardPermanentsOfType {
                count,
                permanent_type,
            }]
        }
        Some(_) => Vec::new(),
        // One chosen card for each slot, as a fixed count of cards prints.
        None => vec![AdditionalCostDefinition::DiscardChosenCard; usize::from(count)],
    };
    Some(())
}

/// The largest X that the payer can pay (rule 601.2h). `None` when the cost
/// list takes no X of this module. One pass over a hand or the battlefield.
pub(in crate::game) fn maximum(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Option<i64> {
    let ability = engine.ability_for_subject(subject)?;
    let costs = engine
        .flashback_x_parts(subject)
        .unwrap_or(&ability.additional_costs);
    if let [AdditionalCostDefinition::BlightX] = costs {
        // Any creature can take the counters; without one only zero is paid.
        let creatures = super::super::keyword_action_blight::objects(engine, player, 1);
        return Some(if creatures.is_empty() {
            0
        } else {
            i64::from(u16::MAX)
        });
    }
    let [AdditionalCostDefinition::DiscardXCards(permanent_type)] = costs else {
        return None;
    };
    let choices = StackChoices::default();
    let count = match permanent_type {
        Some(permanent_type) => engine
            .pending_typed_discard_objects(
                player,
                subject,
                &AdditionalCostDefinition::DiscardPermanentsOfType {
                    count: 1,
                    permanent_type: *permanent_type,
                },
                &choices,
            )
            .len(),
        None => super::chosen_discard::candidates(engine, player, subject, &choices).len(),
    };
    i64::try_from(count).ok()
}

#[cfg(test)]
mod blight_x_tests {
    use super::*;
    use crate::state::{GameInt, VariableId};

    fn choices(value: i64) -> StackChoices {
        let mut choices = StackChoices::default();
        choices.variables.insert(VariableId(0), GameInt::new(value));
        choices
    }

    #[test]
    fn announced_zero_has_no_counter_payment() {
        let mut costs = vec![AdditionalCostDefinition::BlightX];
        assert_eq!(expand(&mut costs, &choices(0)), Some(()));
        assert!(costs.is_empty());
    }

    #[test]
    fn announced_positive_x_expands_to_one_exact_counter_cost() {
        let mut costs = vec![AdditionalCostDefinition::BlightX];
        assert_eq!(expand(&mut costs, &choices(5)), Some(()));
        assert!(matches!(
            costs.as_slice(),
            [AdditionalCostDefinition::Blight(5)]
        ));
    }

    #[test]
    fn missing_negative_or_unrepresentable_x_is_refused_without_expansion() {
        for choices in [
            StackChoices::default(),
            choices(-1),
            choices(i64::from(u16::MAX) + 1),
        ] {
            let mut costs = vec![AdditionalCostDefinition::BlightX];
            assert_eq!(expand(&mut costs, &choices), None);
            assert!(matches!(
                costs.as_slice(),
                [AdditionalCostDefinition::BlightX]
            ));
        }
    }
}
