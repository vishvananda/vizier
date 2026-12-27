use super::collect;
use crate::game::test_support::{CARDS, setup_battlefield};
use crate::state::{
    CopyState, DamageEvent, DamageRecipient, DamageSourceAssignment, FaceOrientation,
    ObjectReference, ObjectRole, Representation, TypedValue, copiable_values_for_object,
};
use vizier_core::{CheckedI64, MatchId, PlayerId};

pub(in crate::game) fn damage_triggers_follow_current_abilities_after_transform_and_copy() {
    const SCHOLAR: &str = "00000000-0000-4000-8000-00000000cd02";
    let source = include_str!("../../../../fixtures/cards/foundation-transform-combat-draw.jsonl");
    let (mut engine, _, _, scholars, _) = setup_battlefield(
        MatchId([91; 16]),
        &format!("{CARDS}\n{source}"),
        &[SCHOLAR, SCHOLAR],
        &[],
    );
    let definition = engine
        .pack
        .catalog()
        .card(engine.pack.id_for_oracle(SCHOLAR).unwrap())
        .unwrap();
    let faces = definition.faces.clone();
    let source = scholars[0];
    let other = scholars[1];
    let mut damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(source),
            combat: true,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game: engine.state.active_game_id(),
                player: PlayerId(2),
                amount: CheckedI64::new(4),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };
    // Repeated transformation keeps the incarnation but changes its abilities.
    for (index, expected) in [(0, 0), (1, 1), (0, 0), (1, 1)] {
        let object = engine.state.objects_mut().get_mut(source).unwrap();
        let Representation::CardLike(card) = &mut object.representation else {
            panic!("card");
        };
        card.face.face = faces[index];
        card.face.orientation = if index == 0 {
            FaceOrientation::Normal
        } else {
            FaceOrientation::Transformed
        };
        let mut observed = Vec::new();
        collect(
            engine.rules_query(),
            &damage,
            &std::collections::BTreeMap::default(),
            engine.state.next_event,
            &mut observed,
        )
        .unwrap();
        assert_eq!(observed.len(), expected);
        if expected == 1 {
            assert_eq!(observed[0].source, ObjectReference::Live(source));
            assert_eq!(observed[0].controller, PlayerId(1));
            assert_eq!(observed[0].captured, [TypedValue::Player(PlayerId(2))]);
        }
    }
    // A second simultaneous instance does not trigger on this one's damage.
    damage.assignments[0].source = ObjectReference::Live(other);
    let mut observed = Vec::new();
    collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert!(observed.is_empty());
    damage.assignments[0].source = ObjectReference::Live(source);
    damage.assignments[0].combat = false;
    collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert!(observed.is_empty());
    damage.assignments[0].combat = true;
    damage.assignments[0].recipients[0] = DamageRecipient::Object {
        object: other,
        amount: CheckedI64::new(1),
    };
    collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert!(observed.is_empty());
    damage.assignments[0].recipients[0] = DamageRecipient::Player {
        game: engine.state.active_game_id(),
        player: PlayerId(2),
        amount: CheckedI64::ZERO,
    };
    collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert!(observed.is_empty());
    damage.assignments[0].recipients[0] = DamageRecipient::Player {
        game: engine.state.active_game_id(),
        player: PlayerId(2),
        amount: CheckedI64::new(4),
    };
    // Copying the front face removes the back-face trigger despite the stored face.
    let copiable = copiable_values_for_object(
        engine.state.objects().get(other).unwrap(),
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )
    .unwrap();
    let timestamp = engine.state.next_timestamp;
    let object = engine.state.objects_mut().get_mut(source).unwrap();
    let Representation::CardLike(card) = &mut object.representation else {
        panic!("card");
    };
    card.copy = Some(Box::new(CopyState {
        copiable,
        copied_from: ObjectReference::Live(other),
        creator: None,
        established_at: timestamp,
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    }));
    collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert!(observed.is_empty());
    // A phased-out permanent contributes no triggers.
    let object = engine.state.objects_mut().get_mut(source).unwrap();
    let Representation::CardLike(card) = &mut object.representation else {
        panic!("card");
    };
    card.copy = None;
    let ObjectRole::Permanent(permanent) = &mut object.role else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    collect(
        engine.rules_query(),
        &damage,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert!(observed.is_empty());
}
