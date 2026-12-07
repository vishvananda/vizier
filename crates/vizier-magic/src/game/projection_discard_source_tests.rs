use super::*;
use crate::game::test_support::{Driver, object_in};
use crate::state::{ObjectReference, ObjectRole, ZoneKind};
use crate::{AbilityActivation, MagicCommand, SemanticIncarnation};
use vizier_core::{MatchId, PlayerId};

#[test]
fn announced_discard_source_is_public_and_has_no_hand_successor_alias() {
    use crate::game::cycling_tests::{CARDS, CYCLER, FILLER};
    let pack = crate::CardPack::from_json_lines(CARDS).unwrap();
    let cycler = pack.id_for_oracle(CYCLER).unwrap();
    let filler = pack.id_for_oracle(FILLER).unwrap();
    let [first, second] = [PlayerId(1), PlayerId(2)];
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([83; 16]),
        [83; 32],
        pack,
        [
            (first, vec![cycler, cycler, filler]),
            (second, vec![filler; 3]),
        ],
        2,
    )
    .unwrap();
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .players
        .get_mut(&first)
        .unwrap()
        .unlimited_mana = true;
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = object_in(&engine, Some(first), ZoneKind::Hand, CYCLER);
    driver.commit(
        &mut engine,
        first,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let stack = *engine.stack_objects().last().unwrap();
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(stack).unwrap().role else {
        panic!()
    };
    let ObjectReference::LastKnown(id) = ability.source else {
        panic!()
    };
    assert!(engine.public_discard_source_snapshot(id));
    assert!(engine.recipient_retained_state(second, id).is_some());
    for viewer in [first, second] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        assert!(graph.snapshots.iter().any(|snapshot| matches!(
            snapshot.incarnation,
            SemanticIncarnation::Departed(_)
        ) && snapshot.representation.card_definition()
            == Some(cycler)));
        assert!(graph.visible_other_hands.is_empty());
    }
    // A retained hand capture alone confers no public permission. Remove the
    // announcing cost witness; the opponent's disclosure fence must close.
    let mut denied = engine.clone();
    let state = denied.state.objects_mut().get_mut(stack).unwrap();
    let ObjectRole::StackAbility(ability) = &mut state.role else {
        panic!()
    };
    ability.activation_cost = None;
    assert!(!denied.public_discard_source_snapshot(id));
    assert!(denied.recipient_retained_state(second, id).is_none());
    assert!(denied.semantic_reference_graph(second).is_err());
    driver.resolve(&mut engine);
    assert!(engine.stack_objects().is_empty());
    assert!(engine.public_discard_source_snapshot(id));
    assert!(engine.recipient_retained_state(second, id).is_some());
    for viewer in [first, second] {
        engine.semantic_reference_graph(viewer).unwrap();
    }
}
