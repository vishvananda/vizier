use super::*;
use crate::state::{LastKnownId, ObjectReference, Timestamp, TurnId};
use crate::{SemanticObjectReference, SemanticReferenceGraph, SemanticSnapshotHandle};

fn snapshot(engine: &MagicEngine) -> LastKnownId {
    let object = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(object).unwrap().role
    else {
        panic!("ability");
    };
    let ObjectReference::LastKnown(id) = ability.source else {
        panic!("snapshot");
    };
    id
}

#[test]
fn semantic_history_preserves_real_tap_and_turn_relationships() {
    let position = super::references::bounced(false, false);
    let engine = &position.position.engine;
    let before = engine.serialization_record();
    let ObjectRole::Permanent(original) = &engine
        .rules_query()
        .last_known(snapshot(engine))
        .unwrap()
        .object
        .role
    else {
        panic!("permanent");
    };
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = position.references(viewer).unwrap();
        let permanent = graph.snapshots[0].permanent.as_ref().unwrap();
        assert!(permanent.tapped); // Paid Sorcerer tap cost before Unsummon.
        assert!(!permanent.phased_out);
        assert_eq!(permanent.damage.marked.get(), 0);
        assert!(permanent.damage.last_marked_at.is_none());
        assert!(permanent.last_declared_attacker_turn.is_none());
        assert_eq!(permanent.controlled_since, graph.history.turn_started_at);
        let rank = |handle| {
            graph
                .history
                .timestamps
                .iter()
                .position(|value| *value == handle)
                .unwrap()
        };
        assert!(rank(permanent.tap_state_epoch) > rank(permanent.battlefield_timestamp));
        // Rebind the three known fixture anchors, through the production mapper.
        // This does not reconstruct a complete historical object or engine root.
        let times = [
            (permanent.controlled_since, original.controlled_since),
            (permanent.tap_state_epoch, original.tap_state_epoch),
            (
                permanent.battlefield_timestamp,
                original.battlefield_timestamp,
            ),
        ];
        let mapped: crate::state::PermanentState = permanent
            .try_map_references(
                |_| -> Result<ObjectReference, ()> { panic!("no damage source") },
                |time| {
                    times
                        .iter()
                        .find(|(handle, _)| handle == time)
                        .map(|(_, value)| *value)
                        .ok_or(())
                },
                |_| -> Result<vizier_core::EventSeq, ()> { panic!("no damage event") },
                |_| -> Result<TurnId, ()> { panic!("no attack turn") },
            )
            .unwrap();
        assert_eq!(&mapped, original);
    }
    assert_eq!(engine.serialization_record(), before);
}

#[test]
fn semantic_history_closes_damage_sources_and_binds_event_anchors() {
    let position = super::references::bounced(false, false);
    let mut engine = (*position.position.engine).clone();
    let id = snapshot(&engine);
    let event = engine.state.next_event;
    let turn = engine.active_flow().turn.turn;
    // Perturb typed history to test mapping independently of this card's damage
    // program. A repeated self-reference must reuse the snapshot node, not loop.
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        let ObjectRole::Permanent(value) = &mut snapshot.object.role else {
            panic!("permanent");
        };
        value.damage.marked = 2.into();
        value.damage.deathtouch_sources = vec![ObjectReference::LastKnown(id); 2];
        value.damage.last_marked_at = Some(event);
        value.last_declared_attacker_turn = Some(turn);
    });
    let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
    assert_eq!(graph.snapshots.len(), 1);
    let permanent = graph.snapshots[0].permanent.as_ref().unwrap();
    assert_eq!(permanent.damage.marked.get(), 2);
    assert_eq!(
        permanent.damage.deathtouch_sources,
        vec![SemanticObjectReference::Snapshot(SemanticSnapshotHandle(1)); 2]
    );
    assert_eq!(
        permanent.last_declared_attacker_turn,
        Some(graph.history.current_turn)
    );
    let event = permanent.damage.last_marked_at.unwrap();
    assert_eq!(
        graph
            .event_order
            .iter()
            .filter(|candidate| **candidate == event)
            .count(),
        1
    );
}

#[test]
fn semantic_history_ignores_private_cursor_gaps_and_rejects_bad_history() {
    let position = super::references::bounced(false, false);
    let original = &position.position.engine;
    let graph: SemanticReferenceGraph = original.semantic_reference_graph(PlayerId(1)).unwrap();
    let mut twin = (**original).clone();
    twin.state.next_timestamp.0 += 10_000;
    twin.state.next_event.0 += 10_000;
    assert_eq!(graph, twin.semantic_reference_graph(PlayerId(1)).unwrap());
    let id = snapshot(original);
    for case in 0..5 {
        let mut engine = (**original).clone();
        let time = engine.state.next_timestamp;
        std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
            let ObjectRole::Permanent(value) = &mut snapshot.object.role else {
                panic!("permanent");
            };
            match case {
                0 => value.tap_state_epoch = Timestamp(time.0 + 1),
                1 => value.base_controller = PlayerId(99),
                2 => value.damage.marked = (-1).into(),
                3 => value.last_declared_attacker_turn = Some(TurnId(0)),
                _ => value.damage.deathtouch_sources = vec![ObjectReference::LastKnown(id); 1025],
            }
        });
        let result = engine.semantic_reference_graph(PlayerId(1));
        if case == 4 {
            assert_eq!(result, Err(SimulationError::WorkBudget));
        } else {
            assert!(result.is_err());
        }
    }
}
