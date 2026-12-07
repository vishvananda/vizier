use super::*;
use crate::game::command::BoundaryPlan;
use crate::{CardPack, MagicCommandMeta, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000001961","name":"Generic Suspect Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"4","oracle_text":"{0}: Suspect this creature."}"#).unwrap();
    let definition = pack.id_for_name("Generic Suspect Subject").unwrap();
    MagicEngine::new_puzzle(
        MatchId([196; 16]),
        [196; 32],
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
    .unwrap()
}
fn stage(engine: &mut MagicEngine, plan: BoundaryPlan) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    let revision = engine.state.revision;
    crate::fault_capture::arm();
    let outcome = engine.commit_plan(meta, RulesSource::Rule(RULE), plan);
    let notes = crate::fault_capture::notes();
    crate::fault_capture::disarm();
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "revision {revision:?}: {outcome:?}: {notes:?}"
    );
}

#[test]
fn concurrent_suspected_permanents_keep_independent_designations() {
    let pack = engine().card_pack().clone();
    let definition = pack.id_for_name("Generic Suspect Subject").unwrap();
    let card = PuzzleCard {
        definition,
        owner: PlayerId(1),
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut engine = MagicEngine::new_puzzle(
        MatchId([197; 16]),
        [197; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![card.clone(), card],
        },
    )
    .unwrap();
    let objects = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let mut changes = Vec::new();
    for object in &objects {
        plan((&engine).into(), &TargetRef::Object(*object), &mut changes).unwrap();
    }
    assert_eq!(changes.len(), 2);
    stage(
        &mut engine,
        BoundaryPlan {
            before: changes,
            ..Default::default()
        },
    );
    let mut changes = Vec::new();
    remove(
        (&engine).into(),
        &TargetRef::Object(objects[0]),
        &mut changes,
    )
    .unwrap();
    plan(
        (&engine).into(),
        &TargetRef::Object(objects[1]),
        &mut changes,
    )
    .unwrap();
    assert_eq!(changes.len(), 1);
    stage(
        &mut engine,
        BoundaryPlan {
            before: changes,
            ..Default::default()
        },
    );
    for (index, object) in objects.iter().enumerate() {
        let designated = engine
            .state
            .objects()
            .get(*object)
            .unwrap()
            .designations
            .iter()
            .any(|record| record.kind == SUSPECTED_DESIGNATION);
        assert_eq!(designated, index == 1);
    }
}
pub(crate) fn suspect_is_unique_survives_phasing_and_resets_on_departure() {
    let mut engine = engine();
    let object = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let mut changes = Vec::new();
    plan((&engine).into(), &TargetRef::Object(object), &mut changes).unwrap();
    plan((&engine).into(), &TargetRef::Object(object), &mut changes).unwrap();
    assert_eq!(changes.len(), 1);
    stage(
        &mut engine,
        BoundaryPlan {
            before: changes,
            ..BoundaryPlan::default()
        },
    );
    let menace = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Menace")
        .unwrap();
    assert!(
        engine
            .rules_query()
            .current_characteristics_shared(object)
            .unwrap()
            .keywords
            .contains(&menace)
    );
    assert!(
        crate::state::combat_participation_restrictions(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            object
        )
        .unwrap()
        .contains(&vizier_content_magic::StaticRestriction::CantBlock)
    );
    let changes = crate::game::phasing::phase_out_mutations(&engine, &[object]).unwrap();
    stage(
        &mut engine,
        BoundaryPlan {
            before: changes,
            ..BoundaryPlan::default()
        },
    );
    let mut changes = Vec::new();
    plan((&engine).into(), &TargetRef::Object(object), &mut changes).unwrap();
    assert!(changes.is_empty());
    let changes = crate::game::phasing::phase_in_mutations(&engine.state, object, false).unwrap();
    stage(
        &mut engine,
        BoundaryPlan {
            before: changes,
            ..BoundaryPlan::default()
        },
    );
    let mut changes = Vec::new();
    plan((&engine).into(), &TargetRef::Object(object), &mut changes).unwrap();
    assert!(changes.is_empty());
    let request = crate::game::zone_move::plan(
        &engine,
        &TargetRef::Object(object),
        engine.location(ZoneKind::Hand, Some(PlayerId(1))),
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    stage(
        &mut engine,
        BoundaryPlan {
            zone_change_batches: vec![vec![request]],
            ..BoundaryPlan::default()
        },
    );
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(
        !engine
            .state
            .objects()
            .get(hand)
            .unwrap()
            .designations
            .iter()
            .any(|record| record.kind == SUSPECTED_DESIGNATION)
    );
    plan((&engine).into(), &TargetRef::Object(object), &mut changes).unwrap();
    plan((&engine).into(), &TargetRef::Object(hand), &mut changes).unwrap();
    assert!(
        changes.is_empty(),
        "a stale object and a nonpermanent cannot be suspected"
    );
    let request = crate::game::zone_move::plan(
        &engine,
        &TargetRef::Object(hand),
        engine.location(ZoneKind::Battlefield, None),
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    stage(
        &mut engine,
        BoundaryPlan {
            zone_change_batches: vec![vec![request]],
            ..BoundaryPlan::default()
        },
    );
    let returned = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    assert_ne!(returned, object);
    for (_, snapshot) in engine
        .state
        .last_known
        .iter()
        .filter(|(_, snapshot)| snapshot.object.id == object)
    {
        assert!(
            snapshot
                .object
                .designations
                .iter()
                .any(|record| record.kind == SUSPECTED_DESIGNATION
                    && record.duration
                        == Duration::WhileSource(ObjectReference::LastKnown(snapshot.id))),
            "historical information keeps the designation on its own snapshot"
        );
    }
    plan((&engine).into(), &TargetRef::Object(returned), &mut changes).unwrap();
    assert_eq!(changes.len(), 1, "the new incarnation can become suspected");
}
