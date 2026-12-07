//! Focused lifecycle assertions invoked by the accepted state-based test.
use super::super::command::BoundaryPlan;
use super::*;
use crate::{PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

fn stage(engine: &mut MagicEngine, plan: BoundaryPlan) {
    crate::fault_capture::arm();
    let meta = crate::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(engine.state.revision.0 + 1),
        actor: vizier_core::ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    let outcome = engine.commit_plan(meta, RulesSource::Rule(PREPARATION_RULE), plan);
    assert!(
        matches!(outcome, crate::MagicOutcome::Committed(_)),
        "prepared boundary: {outcome:?}, {:?}",
        crate::fault_capture::notes()
    );
    crate::fault_capture::disarm();
}

fn prepare(engine: &mut MagicEngine, object: ObjectId) {
    let mut mutations = Vec::new();
    plan(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        &TargetRef::Object(object),
        &mut mutations,
    )
    .unwrap();
    stage(
        engine,
        BoundaryPlan {
            before: mutations,
            ..BoundaryPlan::default()
        },
    );
}

pub(in crate::game) fn assert_lifecycle() {
    let pack = crate::CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/prepared-foundation.jsonl"
    ))
    .unwrap();
    let definition = pack.id_for_name("Generic Prepared Creature").unwrap();
    let ordinary = pack.id_for_name("Generic Unprepared Creature").unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([72; 16]),
        [22; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: [definition, definition, ordinary]
                .into_iter()
                .map(|definition| PuzzleCard {
                    definition,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let subjects = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let source = subjects[0];
    let mut mutations = Vec::new();
    for object in [source, source, subjects[1], subjects[2]] {
        plan(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            &TargetRef::Object(object),
            &mut mutations,
        )
        .unwrap();
    }
    assert_eq!(
        mutations.len(),
        6,
        "two unique prepared creatures; ordinary creature and duplicate are no-ops"
    );
    stage(
        &mut engine,
        BoundaryPlan {
            before: mutations,
            ..BoundaryPlan::default()
        },
    );
    let copy = engine.prepared_spell_copy(source).expect("linked copy");
    assert_ne!(
        Some(copy),
        engine.prepared_spell_copy(subjects[1]),
        "allocation accounts for pending creations"
    );
    assert_eq!(engine.prepared_spell_copy(subjects[2]), None);
    assert!(super::super::exile_play_permission::allows(
        &engine,
        PlayerId(1),
        copy
    ));
    let ObjectRole::Permanent(before) = engine.state.objects().get(source).unwrap().role.clone()
    else {
        panic!("permanent");
    };
    let mut after = before.clone();
    after.base_controller = PlayerId(2);
    stage(
        &mut engine,
        BoundaryPlan {
            before: vec![MagicEventKind::PermanentChanged {
                object: source,
                before,
                after,
                tapped_by: None,
            }],
            ..BoundaryPlan::default()
        },
    );
    assert!(super::super::exile_play_permission::allows(
        &engine,
        PlayerId(2),
        copy
    ));
    assert!(!super::super::exile_play_permission::allows(
        &engine,
        PlayerId(1),
        copy
    ));
    let change = unprepare_on_cast(engine.rules_query(), copy).expect("cast removes designation");
    assert_eq!(
        unprepare_object(engine.rules_query(), source),
        Some(change.clone()),
        "direct object operation preserves the cast consequence"
    );
    assert!(
        unprepare_object(engine.rules_query(), subjects[2]).is_none(),
        "an ordinary unprepared object is a no-op"
    );
    stage(
        &mut engine,
        BoundaryPlan {
            before: vec![change],
            ..BoundaryPlan::default()
        },
    );
    assert_eq!(engine.prepared_spell_copy(source), None);
    assert!(
        engine.prepared_spell_copy(subjects[1]).is_some(),
        "only the unprepared source loses its copy"
    );
    assert!(engine.state.objects().get(copy).is_none());
    prepare(&mut engine, source);
    assert!(
        engine.prepared_spell_copy(source).is_some(),
        "fresh preparation after casting"
    );
    assert_phase_and_departure(&mut engine, source);
}

fn assert_phase_and_departure(engine: &mut MagicEngine, source: ObjectId) {
    let before = engine.prepared_spell_copy(source).unwrap();
    let mutations = super::super::phasing::phase_out_mutations(engine, &[source]).unwrap();
    stage(
        engine,
        BoundaryPlan {
            before: mutations,
            ..BoundaryPlan::default()
        },
    );
    assert!(!super::super::exile_play_permission::allows(
        engine,
        PlayerId(2),
        before
    ));
    assert!(
        engine.state.objects().get(before).is_none(),
        "phasing out retires the old copy"
    );
    let mutations =
        super::super::phasing::phase_in_mutations(&engine.state, source, false).unwrap();
    stage(
        engine,
        BoundaryPlan {
            before: mutations,
            ..BoundaryPlan::default()
        },
    );
    let after = engine
        .prepared_spell_copy(source)
        .expect("phase-in creates a new copy");
    assert_ne!(before, after);
    let request = super::super::zone_move::plan(
        engine.rules_query(),
        &TargetRef::Object(source),
        engine.location(ZoneKind::Hand, Some(PlayerId(1))),
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    stage(
        engine,
        BoundaryPlan {
            zone_change_batches: vec![vec![request]],
            ..BoundaryPlan::default()
        },
    );
    assert!(
        engine.state.objects().get(after).is_none(),
        "state-based actions retire the departed source's copy"
    );
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let request = super::super::zone_move::plan(
        engine.rules_query(),
        &TargetRef::Object(hand),
        engine.location(ZoneKind::Battlefield, None),
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    stage(
        engine,
        BoundaryPlan {
            zone_change_batches: vec![vec![request]],
            ..BoundaryPlan::default()
        },
    );
    let returned = *engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .last()
        .unwrap();
    assert_ne!(returned, source);
    assert_eq!(engine.prepared_spell_copy(returned), None);
    assert_eq!(engine.prepared_spell_copy(source), None);
    assert!(!super::super::exile_play_permission::allows(
        engine,
        PlayerId(2),
        after
    ));
    prepare(engine, returned);
    assert!(engine.prepared_spell_copy(returned).is_some());
}

#[test]
fn prepared_lifecycle_keeps_concurrent_instances_independent() {
    super::super::monstrosity::tests::assert_lifecycle();
    super::super::renown_tests::incarnation_status_survives_counter_removal_and_phasing_but_not_zone_changes();
    super::super::suspect::tests::suspect_is_unique_survives_phasing_and_resets_on_departure();
    assert_lifecycle();
}

#[test]
fn cast_planning_preserves_other_cast_methods() {
    let pack = crate::CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/prepared-foundation.jsonl"
    ))
    .unwrap();
    let definition = pack.id_for_name("Generic Unprepared Creature").unwrap();
    let engine = MagicEngine::new_puzzle(
        MatchId([73; 16]),
        [23; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    let object = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let request = ZoneChangeRequest::retire(object)
        .with_cast_method(Some(super::super::suspend::SUSPEND_CAST))
        .with_face_down(None);
    let mut mutations = Vec::new();
    let mut batches = Vec::new();
    push_cast(
        engine.rules_query(),
        object,
        request.clone(),
        &mut mutations,
        &mut batches,
    );
    assert!(mutations.is_empty());
    assert_eq!(batches, vec![vec![request]]);
}
