use super::scalars::action;
use super::*;
use crate::state::{AbilityInstanceId, ModeId, ObjectReference, StackAbilityState, TypedValue};
use crate::{LocalActivatedAnnouncement, SemanticActivatedAnnouncement, SimulationActionKind};

fn announcement(
    position: &SemanticPosition,
) -> (ObjectId, StackAbilityState, SemanticActivatedAnnouncement) {
    let engine = &position.position.engine;
    let object = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(object).unwrap().role
    else {
        panic!("ability")
    };
    let graph = position.references(PlayerId(1)).unwrap();
    let facts = graph.stack[0].references.activated.clone().unwrap();
    (object, ability.as_ref().clone(), facts)
}

fn local(ability: &StackAbilityState) -> LocalActivatedAnnouncement {
    LocalActivatedAnnouncement {
        source: ability.source.clone(),
        choices: ability.choices.clone(),
        cost: ability.activation_cost.clone().unwrap(),
        payment: ability.payment.clone(),
        instance: AbilityInstanceId(9_000),
        created_by: ability.created_by,
        source_tap_epoch: ability.source_tap_epoch,
        ninjutsu: None,
        link_origin: None,
    }
}

pub(super) fn reconstructed(position: &SemanticPosition) -> SemanticPosition {
    let (object, ability, facts) = announcement(position);
    let mut engine = (*position.position.engine).clone();
    let reconstructed = facts.reconstruct(&engine, local(&ability)).unwrap();
    assert_eq!(reconstructed.program, ability.program);
    assert_eq!(reconstructed.captured, ability.captured);
    assert_eq!(reconstructed.activation_cost, ability.activation_cost);
    assert_eq!(reconstructed.payment, ability.payment);
    assert_ne!(reconstructed.instance, ability.instance);
    let object_state = crate::game::stack_object::ability(&engine.state, object, reconstructed);
    *engine.state.objects_mut().get_mut(object).unwrap() = object_state;
    vizier_core::ValidateDomain::validate(&engine.state).unwrap();
    crate::state::validate_pinned_content(&engine.state, &engine.pack).unwrap();
    HypotheticalPosition::new(engine, 95, BTreeMap::new())
        .into_semantic_position()
        .unwrap()
}

fn resolve(position: &SemanticPosition) -> SemanticPosition {
    action(
        &action(position, SimulationActionKind::Pass),
        SimulationActionKind::Pass,
    )
}

#[test]
fn semantic_activated_announcements_reconstruct_real_departed_sources_and_costs() {
    for self_target in [false, true] {
        let original = super::references::bounced(self_target, false);
        let before = original.position.engine.serialization_record();
        let mapped = reconstructed(&original);
        for position in [&original, &mapped] {
            let resolved = resolve(position);
            assert!(resolved.observe(PlayerId(1)).unwrap().stack.is_empty());
            assert_eq!(
                resolved
                    .position
                    .engine
                    .player(PlayerId(2))
                    .unwrap()
                    .life
                    .get(),
                if self_target { 20 } else { 19 }
            );
            assert_eq!(hand(resolved.context(PlayerId(1)).unwrap()).len(), 1);
        }
        assert_eq!(original.position.engine.serialization_record(), before);
    }
    let original = super::cost_sources::departed(false);
    let mapped = reconstructed(&original);
    for position in [&original, &mapped] {
        let resolved = resolve(position);
        assert!(resolved.observe(PlayerId(1)).unwrap().stack.is_empty());
        assert_eq!(hand(resolved.context(PlayerId(1)).unwrap()).len(), 1);
        assert!(
            resolved
                .position
                .engine
                .player(PlayerId(1))
                .unwrap()
                .mana
                .is_empty()
        );
    }
}

#[test]
fn semantic_activated_announcements_reject_wrong_content_and_local_bindings() {
    let original = super::references::bounced(false, false);
    let (_, ability, facts) = announcement(&original);
    let engine = &original.position.engine;
    for kind in 0..4 {
        let mut invalid = facts.clone();
        match kind {
            0 => invalid.cardpack_hash = vizier_core::Hash256([0; 32]),
            1 => invalid.owner = PlayerId(99),
            2 => invalid.controller = PlayerId(99),
            _ => invalid.definition = vizier_content_magic::AbilityDefId::from_index(u32::MAX),
        }
        assert!(invalid.reconstruct(engine, local(&ability)).is_err());
    }
    for kind in 0..4 {
        let mut invalid = local(&ability);
        match kind {
            0 => invalid.choices.modes.push(ModeId(99)),
            1 => invalid.choices.modes = vec![ModeId(0); 65],
            2 => {
                invalid.source =
                    ObjectReference::LastKnown(crate::state::LastKnownId::from_index(u32::MAX));
            }
            _ => invalid.created_by = vizier_core::EventSeq(u64::MAX),
        }
        assert!(facts.reconstruct(engine, invalid).is_err());
    }
}

#[test]
fn semantic_activated_announcements_refuse_unexplained_private_captures() {
    let original = super::references::bounced(false, false);
    let (object, _, _) = announcement(&original);
    for count in [1, 65] {
        let mut engine = (*original.position.engine).clone();
        let ObjectRole::StackAbility(ability) =
            &mut engine.state.objects_mut().get_mut(object).unwrap().role
        else {
            panic!("ability")
        };
        ability.captured = vec![TypedValue::Integer(99.into()); count];
        let expected = if count == 65 {
            crate::SimulationError::WorkBudget
        } else {
            crate::SimulationError::IncompleteKnowledge
        };
        assert_eq!(
            engine.semantic_reference_graph(PlayerId(1)).unwrap_err(),
            expected
        );
    }
    let mut engine = (*original.position.engine).clone();
    let ObjectRole::StackAbility(ability) =
        &mut engine.state.objects_mut().get_mut(object).unwrap().role
    else {
        panic!("ability")
    };
    ability.program = vizier_content_magic::ProgramId::from_index(u32::MAX);
    assert_eq!(
        engine.semantic_reference_graph(PlayerId(1)).unwrap_err(),
        crate::SimulationError::IncompleteKnowledge
    );
}
