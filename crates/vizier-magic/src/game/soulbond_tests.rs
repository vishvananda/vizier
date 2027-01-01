use super::*;
use crate::game::command::BoundaryPlan;
use crate::{MagicCommandMeta, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{ActorId, ClientCommandId, MatchId};

fn engine() -> (MagicEngine, Vec<ObjectId>) {
    let sources = [
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b095", "name":"Generic Soulbond Subject", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"2", "oracle_text":"Soulbond\nAs long as this creature is paired with another creature, each of those creatures has trample.", "keywords":["Soulbond"]}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b096", "name":"Generic Partner", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"2", "oracle_text":""}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b097", "name":"Generic Other Partner", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"2", "oracle_text":""}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b098", "name":"Generic Opponent", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"2", "oracle_text":""}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b099", "name":"Generic Noncreature", "layout":"normal", "type_line":"Artifact", "oracle_text":"{T}: Add {C}."}),
    ];
    let pack = crate::CardPack::from_json_lines(
        &sources
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let names = [
        "Generic Soulbond Subject",
        "Generic Partner",
        "Generic Other Partner",
        "Generic Opponent",
        "Generic Noncreature",
    ];
    let cards = names
        .iter()
        .enumerate()
        .map(|(index, name)| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: PlayerId(if index == 3 { 2 } else { 1 }),
            zone: if index == 0 {
                ZoneKind::Hand
            } else {
                ZoneKind::Battlefield
            },
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([95; 16]),
        [95; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    // The fixture starts with unpaired creatures already in play. Moving all
    // of them in one gameplay batch would require ordering soulbond triggers
    // during puzzle setup, where there is no player command to resume.
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let batch = engine
        .zone_batch(&[crate::state::ZoneChangeRequest::move_to(
            source,
            engine.state.active_game_id(),
            battlefield,
            crate::state::RegionPlacement::Top,
            crate::game::test_support::settled_permanent(&engine, PlayerId(1)),
        )])
        .unwrap();
    let mut setup = crate::game::semantic_setup::SemanticSetup::new(engine).unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    let engine = setup.finish().unwrap();
    let objects = names
        .into_iter()
        .map(|name| {
            let definition = engine.pack.id_for_name(name).unwrap();
            engine
                .objects_in(battlefield)
                .iter()
                .copied()
                .find(|object| engine.card_definition(*object) == Some(definition))
                .unwrap()
        })
        .collect();
    (engine, objects)
}

#[track_caller]
fn apply(engine: &mut MagicEngine, mutations: Vec<MagicEventKind>) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    let outcome = engine.commit_plan(
        meta,
        RulesSource::Rule(crate::state::RuleTag(70295)),
        BoundaryPlan {
            before: mutations,
            ..BoundaryPlan::default()
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn pair(engine: &mut MagicEngine, source: ObjectId, partner: ObjectId) {
    let mut mutations = Vec::new();
    plan(
        engine,
        &TargetRef::Object(source),
        &TargetRef::Object(partner),
        PlayerId(1),
        &mut mutations,
    )
    .unwrap();
    apply(engine, mutations);
}

fn either_entry_filters_unpaired_creatures_you_control() {
    let (engine, objects) = engine();
    let subject = objects[0];
    let choices = partners(
        (&engine).into(),
        &TargetRef::Object(subject),
        &ObjectReference::Live(subject),
        PlayerId(1),
    )
    .unwrap();
    assert_eq!(
        choices,
        vec![TargetRef::Object(objects[1]), TargetRef::Object(objects[2])]
    );
    for (entering, expected) in [(objects[1], true), (objects[3], false), (objects[4], false)] {
        assert_eq!(
            observation_holds(
                (&engine).into(),
                &ObjectReference::Live(subject),
                &ObjectReference::Live(entering),
                PlayerId(1)
            )
            .unwrap(),
            expected
        );
    }
}

fn pairing_is_symmetric_and_prevents_repairing() {
    let (mut engine, objects) = engine();
    pair(&mut engine, objects[0], objects[1]);
    assert_eq!(
        engine.rules_query().paired_partner(objects[0]),
        Some(objects[1])
    );
    assert_eq!(
        engine.rules_query().paired_partner(objects[1]),
        Some(objects[0])
    );
    assert!(
        !source_available(
            (&engine).into(),
            &ObjectReference::Live(objects[0]),
            PlayerId(1)
        )
        .unwrap()
    );
    let mut mutations = Vec::new();
    plan(
        &engine,
        &TargetRef::Object(objects[0]),
        &TargetRef::Object(objects[2]),
        PlayerId(1),
        &mut mutations,
    )
    .unwrap();
    assert!(mutations.is_empty());
}

fn control_change_of_both_creatures_still_ends_pair() {
    let (mut engine, objects) = engine();
    pair(&mut engine, objects[0], objects[1]);
    let timestamp = crate::state::Timestamp(engine.state.next_timestamp.0 + 1);
    for object in &objects[..2] {
        let ObjectRole::Permanent(permanent) =
            &mut engine.state.objects_mut().get_mut(*object).unwrap().role
        else {
            panic!("permanent")
        };
        permanent.base_controller = PlayerId(2);
        permanent.controlled_since = timestamp;
    }
    assert_eq!(
        invalid_relations(&engine.state, &engine.pack, &engine.characteristic_rules)
            .unwrap()
            .len(),
        1
    );
}

fn phasing_preserves_pair_and_phased_creatures_cannot_be_chosen() {
    let (mut engine, objects) = engine();
    pair(&mut engine, objects[0], objects[1]);
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(objects[1]).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.phased_out = true;
    assert!(
        invalid_relations(&engine.state, &engine.pack, &engine.characteristic_rules)
            .unwrap()
            .is_empty()
    );
    assert!(
        !observation_holds(
            (&engine).into(),
            &ObjectReference::Live(objects[2]),
            &ObjectReference::Live(objects[1]),
            PlayerId(1)
        )
        .unwrap()
    );
}

fn resolving_condition_rechecks_original_entering_creature() {
    let (mut engine, objects) = engine();
    let definition = engine
        .pack
        .abilities(engine.pack.id_for_name("Generic Soulbond Subject").unwrap())[0]
        .clone();
    let source = ObjectReference::Live(objects[0]);
    let capture = [TypedValue::Object(ObjectReference::Live(objects[1]))];
    assert!(
        captured_condition(
            (&engine).into(),
            &source,
            PlayerId(1),
            definition.trigger.as_ref().unwrap(),
            &capture
        )
        .unwrap()
    );
    pair(&mut engine, objects[2], objects[1]);
    assert!(
        !captured_condition(
            (&engine).into(),
            &source,
            PlayerId(1),
            definition.trigger.as_ref().unwrap(),
            &capture
        )
        .unwrap()
    );
}

fn paired_grant_applies_to_both_and_stops_when_pair_ends() {
    let (mut engine, objects) = engine();
    let trample = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Trample")
        .unwrap();
    assert!(
        !engine
            .rules_query()
            .current_characteristics(objects[0])
            .unwrap()
            .keywords
            .contains(&trample)
    );
    pair(&mut engine, objects[0], objects[1]);
    for object in &objects[..2] {
        assert!(
            engine
                .rules_query()
                .current_characteristics(*object)
                .unwrap()
                .keywords
                .contains(&trample)
        );
    }
    assert!(
        !engine
            .rules_query()
            .current_characteristics(objects[2])
            .unwrap()
            .keywords
            .contains(&trample)
    );
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(objects[1]).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.base_controller = PlayerId(2);
    let changes =
        invalid_relations(&engine.state, &engine.pack, &engine.characteristic_rules).unwrap();
    apply(&mut engine, changes);
    for object in &objects[..2] {
        assert!(
            !engine
                .rules_query()
                .current_characteristics(*object)
                .unwrap()
                .keywords
                .contains(&trample)
        );
    }
}

pub(crate) fn assert_support() {
    either_entry_filters_unpaired_creatures_you_control();
    pairing_is_symmetric_and_prevents_repairing();
    control_change_of_both_creatures_still_ends_pair();
    phasing_preserves_pair_and_phased_creatures_cannot_be_chosen();
    resolving_condition_rechecks_original_entering_creature();
    paired_grant_applies_to_both_and_stops_when_pair_ends();
}

#[test]
fn concurrent_pairs_preserve_other_pair_when_partner_reenters() {
    let (mut engine, objects) = engine();
    pair(&mut engine, objects[0], objects[1]);
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(objects[3]).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.base_controller = PlayerId(1);
    pair(&mut engine, objects[2], objects[3]);
    assert_eq!(
        engine.rules_query().paired_partner(objects[2]),
        Some(objects[3])
    );
    let role = engine.state.objects().get(objects[1]).unwrap().role.clone();
    super::super::test_support::move_to_zone(
        &mut engine,
        objects[1],
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        500,
    );
    let changes =
        invalid_relations(&engine.state, &engine.pack, &engine.characteristic_rules).unwrap();
    assert!(
        changes.is_empty(),
        "zone departure already removes its pair"
    );
    assert_eq!(engine.rules_query().paired_partner(objects[0]), None);
    assert_eq!(
        engine.rules_query().paired_partner(objects[2]),
        Some(objects[3])
    );
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    super::super::test_support::move_to_zone(
        &mut engine,
        hand,
        ZoneKind::Battlefield,
        None,
        role,
        501,
    );
    let returned = *engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|&&id| !objects.contains(&id))
        .unwrap();
    assert_ne!(returned, objects[1]);
    assert_eq!(engine.rules_query().paired_partner(returned), None);
    assert!(
        partners(
            (&engine).into(),
            &TargetRef::Object(objects[0]),
            &ObjectReference::Live(returned),
            PlayerId(1)
        )
        .unwrap()
        .contains(&TargetRef::Object(returned))
    );
}
