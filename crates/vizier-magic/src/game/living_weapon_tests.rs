use super::*;
use crate::{
    CardPack,
    state::{RegionPlacement, ZoneChangeRequest, ZoneKind},
};
use vizier_core::{MatchId, ObjectId};

fn apply(engine: &mut MagicEngine, event: MagicEventKind) {
    let event = super::super::command::boundary_event(
        &engine.state,
        RulesSource::Rule(crate::state::RuleTag(7292)),
        crate::state::CauseRef::Rule(crate::state::RuleTag(7292)),
        None,
        event,
    );
    crate::state::apply_committed_batch(&mut engine.state, &[event]).unwrap();
}

fn fixture(battlefield: bool) -> (MagicEngine, ObjectId, TokenDefId) {
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007292", "name":"Generic Living Equipment", "layout":"normal", "mana_cost":"{0}", "type_line":"Artifact — Equipment", "oracle_text":"Living weapon\nEquipped creature gets +1/+1.", "keywords":["Living weapon"]}).to_string();
    let pack = CardPack::from_json_lines(&source).unwrap();
    let definition = pack.catalog().cards[0].id;
    let token = pack.catalog().tokens[0].id;
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"living-rule-test"),
        [74; 32],
        pack,
        [
            (PlayerId(1), vec![definition]),
            (PlayerId(2), vec![definition]),
        ],
        1,
    )
    .unwrap();
    let mut source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    if battlefield {
        let batch = engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                source,
                engine.state.active_game_id(),
                engine.location(ZoneKind::Battlefield, None),
                RegionPlacement::Top,
                super::super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false),
            )])
            .unwrap();
        source = batch.transitions[0].successors[0].object.id;
        apply(&mut engine, MagicEventKind::ZoneChanged(batch));
    }
    (engine, source, token)
}

pub(in crate::game) fn creation_attaches_before_state_based_actions_and_uses_trigger_controller() {
    let (mut engine, source, token) = fixture(true);
    let events = plan(
        &engine,
        &ObjectReference::Live(source),
        PlayerId(2),
        token,
        &[],
    )
    .unwrap();
    let [
        MagicEventKind::ObjectCreated { object, .. },
        MagicEventKind::RelationCreated(relation),
    ] = events.as_slice()
    else {
        panic!("creation then attachment");
    };
    let germ = object.id;
    assert_eq!(
        object.representation.card_like().unwrap().intrinsic_owner(),
        Some(PlayerId(2))
    );
    assert_eq!(
        relation.from,
        crate::state::RelationEndpoint::Object(source)
    );
    assert_eq!(relation.to, crate::state::RelationEndpoint::Object(germ));
    for event in events {
        apply(&mut engine, event);
    }
    let current = engine.current_characteristics(germ).unwrap();
    assert_eq!(current.controller, Some(PlayerId(2)));
    assert_eq!(current.power, Some(1.into()));
    assert_eq!(current.toughness, Some(1.into()));
}

pub(in crate::game) fn missing_battlefield_source_does_not_cancel_creation() {
    let (engine, source, token) = fixture(false);
    let events = plan(
        &engine,
        &ObjectReference::Live(source),
        PlayerId(1),
        token,
        &[],
    )
    .unwrap();
    assert!(matches!(
        events.as_slice(),
        [MagicEventKind::ObjectCreated { .. }]
    ));
}

#[test]
fn repeated_creation_reserves_objects_and_rehomes_attachment_in_one_transaction() {
    let (mut engine, source, token) = fixture(true);
    let first = plan(
        &engine,
        &ObjectReference::Live(source),
        PlayerId(1),
        token,
        &[],
    )
    .unwrap();
    let second = plan(
        &engine,
        &ObjectReference::Live(source),
        PlayerId(1),
        token,
        &first,
    )
    .unwrap();
    let [
        MagicEventKind::ObjectCreated {
            object: first_object,
            ..
        },
        MagicEventKind::RelationCreated(first_relation),
    ] = first.as_slice()
    else {
        panic!("first creation and attachment")
    };
    let [
        MagicEventKind::ObjectCreated {
            object: second_object,
            ..
        },
        MagicEventKind::RelationRemoved { relation, .. },
        MagicEventKind::RelationCreated(second_relation),
    ] = second.as_slice()
    else {
        panic!("second creation and reattachment")
    };
    assert_ne!(first_object.id, second_object.id);
    assert_eq!(*relation, first_relation.id);
    assert_eq!(
        second_relation.to,
        crate::state::RelationEndpoint::Object(second_object.id)
    );
    let (first_id, second_id) = (first_object.id, second_object.id);
    for event in first.into_iter().chain(second) {
        apply(&mut engine, event);
    }
    assert_eq!(
        engine.current_characteristics(first_id).unwrap().toughness,
        Some(0.into())
    );
    assert_eq!(
        engine.current_characteristics(second_id).unwrap().toughness,
        Some(1.into())
    );
}

#[test]
fn departed_source_cannot_attach_through_a_returned_incarnation() {
    let (mut engine, source, token) = fixture(true);
    let leave = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            source,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            crate::state::ObjectRole::ZoneCard,
        )])
        .unwrap();
    let graveyard = leave.transitions[0].successors[0].object.id;
    apply(&mut engine, MagicEventKind::ZoneChanged(leave));
    let enter = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            graveyard,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            super::super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false),
        )])
        .unwrap();
    let returned = enter.transitions[0].successors[0].object.id;
    apply(&mut engine, MagicEventKind::ZoneChanged(enter));
    assert_ne!(source, returned);
    let events = plan(
        &engine,
        &ObjectReference::Live(source),
        PlayerId(1),
        token,
        &[],
    )
    .unwrap();
    assert!(matches!(
        events.as_slice(),
        [MagicEventKind::ObjectCreated { .. }]
    ));
    let events = plan(
        &engine,
        &ObjectReference::Live(returned),
        PlayerId(1),
        token,
        &[],
    )
    .unwrap();
    assert!(matches!(
        events.as_slice(),
        [
            MagicEventKind::ObjectCreated { .. },
            MagicEventKind::RelationCreated(_)
        ]
    ));
}
