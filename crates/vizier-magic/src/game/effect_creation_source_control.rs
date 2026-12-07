//! A source-bound control interval can renew during resolution (CR 611.2b).
use super::{EngineFault, MagicEventKind, ObjectReference, RulesQuery, RulesSource};
use crate::state::{CauseRef, StackAbilityState, Timestamp};
use vizier_content_magic::ProgramId;
use vizier_core::PlayerId;

pub(in crate::game) fn announcement_epoch(
    query: RulesQuery<'_>,
    program: ProgramId,
    source: &ObjectReference,
    controller: PlayerId,
) -> Option<Timestamp> {
    super::super::program_action::records_source_control(query.pack.catalog(), program)
        .then(|| epoch(query, source, controller).ok().flatten())
        .flatten()
}

fn epoch(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    player: PlayerId,
) -> Result<Option<Timestamp>, EngineFault> {
    let ObjectReference::Live(object) = source else {
        return Ok(None);
    };
    if !query
        .object(*object)
        .is_some_and(|record| matches!(record.role, crate::state::ObjectRole::Permanent(_)))
    {
        return Ok(None);
    }
    query
        .control_epoch(*object, player)
        .map_err(|_| EngineFault::Characteristics)
}

pub(super) fn admits(
    query: RulesQuery<'_>,
    object: &ObjectReference,
    ability: &StackAbilityState,
    mutations: &[MagicEventKind],
) -> Result<bool, EngineFault> {
    let previous = epoch(query, &ability.source, ability.controller)?;
    let stack = &query.active_flow().stack;
    let started_at = stack
        .resolving_since
        .filter(|_| stack.resolving.as_ref() == Some(object))
        .unwrap_or(query.next_timestamp());
    let qualifies = |current: Timestamp| {
        ability
            .source_control_epoch
            .is_none_or(|announced| current == announced)
            || current >= started_at
    };
    if mutations.is_empty() {
        return Ok(previous.is_some_and(qualifies));
    }
    query.with_staged_changes(
        &RulesSource::Object(object.clone()),
        CauseRef::Event(ability.created_by),
        mutations,
        |staged| {
            let current = epoch(staged, &ability.source, ability.controller)?;
            Ok(current.is_some_and(|current| Some(current) != previous || qualifies(current)))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::test_support::{BEARS, CARDS, setup_battlefield};
    use crate::state::{
        AbilityInstanceId, ObjectRole, PaymentRecord, RuleTag, StackAbilityKind, StackChoices,
        TriggerId,
    };
    use vizier_content_magic::AbilityDefId;
    use vizier_core::{EventSeq, MatchId};

    #[test]
    fn only_control_regained_during_resolution_renews_an_ended_interval() {
        let (mut engine, _, mut driver, allies, _) =
            setup_battlefield(MatchId(*b"source-duration!"), CARDS, &[BEARS], &[]);
        let object = allies[0];
        let source = ObjectReference::Live(object);
        let a = PlayerId(1);
        let b = PlayerId(2);
        let ability = StackAbilityState {
            is_copy: false,
            instance: AbilityInstanceId(1),
            owner: a,
            controller: a,
            kind: StackAbilityKind::Triggered {
                trigger: TriggerId(1),
            },
            definition: AbilityDefId::from_index(0),
            source: source.clone(),
            captured: Vec::new(),
            program: ProgramId::from_index(0),
            choices: StackChoices::default(),
            activation_cost: None,
            source_tap_epoch: None,
            source_control_epoch: epoch(engine.rules_query(), &source, a).unwrap(),
            payment: PaymentRecord {
                payments: Vec::new(),
            },
            created_by: EventSeq(0),
        };
        assert!(ability.source_control_epoch.is_some());
        assert!(admits(engine.rules_query(), &source, &ability, &[]).unwrap());

        let change = |query: RulesQuery<'_>, controller| {
            let ObjectRole::Permanent(before) = &query.object(object).unwrap().role else {
                panic!("expected a permanent");
            };
            let mut after = before.clone();
            after.base_controller = controller;
            after.controlled_since = query.next_timestamp();
            MagicEventKind::PermanentChanged {
                object,
                before: before.clone(),
                after,
                tapped_by: None,
            }
        };
        let commit_change = |engine: &mut crate::MagicEngine,
                             driver: &mut crate::game::test_support::Driver,
                             event| {
            let outcome = engine.commit(
                driver.meta(engine, a),
                RulesSource::Rule(RuleTag(997)),
                vec![event],
            );
            assert!(
                matches!(outcome, crate::MagicOutcome::Committed(_)),
                "{outcome:?}"
            );
            driver.next_command += 1;
        };
        let lose = change(engine.rules_query(), b);
        commit_change(&mut engine, &mut driver, lose);
        assert!(!admits(engine.rules_query(), &source, &ability, &[]).unwrap());
        let regain = change(engine.rules_query(), a);
        assert!(
            admits(
                engine.rules_query(),
                &source,
                &ability,
                std::slice::from_ref(&regain)
            )
            .unwrap()
        );
        commit_change(&mut engine, &mut driver, regain);
        assert!(!admits(engine.rules_query(), &source, &ability, &[]).unwrap());
    }
}
