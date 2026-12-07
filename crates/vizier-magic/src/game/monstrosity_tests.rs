use super::*;
use crate::game::command::BoundaryPlan;
use crate::state::{RulesSource, ZoneKind};
use crate::{CardPack, MagicCommandMeta, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

fn engine(counters: u32) -> MagicEngine {
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000000150","name":"Generic Monstrosity Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"3","oracle_text":"{1}: Monstrosity 3.","keywords":["Monstrosity"]}"#).unwrap();
    let definition = pack.id_for_name("Generic Monstrosity Subject").unwrap();
    MagicEngine::new_puzzle(
        MatchId([15; 16]),
        [15; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: counters,
                attached_to: None,
            }],
        },
    )
    .unwrap()
}

fn subject(engine: &MagicEngine) -> vizier_core::ObjectId {
    engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0]
}

fn stage(engine: &mut MagicEngine, changes: Vec<MagicEventKind>) {
    stage_plan(
        engine,
        BoundaryPlan {
            before: changes,
            ..BoundaryPlan::default()
        },
    );
}

fn stage_plan(engine: &mut MagicEngine, plan: BoundaryPlan) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    assert!(matches!(
        engine.commit_plan(meta, RulesSource::Rule(RuleTag(70137)), plan),
        MagicOutcome::Committed(_)
    ));
}

fn apply(engine: &mut MagicEngine, amount: i64) {
    let mut changes = Vec::new();
    plan(
        (&*engine).into(),
        &TargetRef::Object(subject(engine)),
        amount,
        &mut changes,
    )
    .unwrap();
    stage(engine, changes);
}

fn counters_do_not_define_monstrosity_and_removing_them_does_not_reset_it() {
    let mut engine = engine(2);
    let object = subject(&engine);
    apply(&mut engine, 3);
    assert_eq!(
        engine.state.objects().get(object).unwrap().counters
            [&super::super::PLUS_ONE_PLUS_ONE_COUNTER]
            .get(),
        5
    );
    assert!(
        engine
            .state
            .objects()
            .get(object)
            .unwrap()
            .designations
            .iter()
            .any(|d| d.kind == MONSTROUS_DESIGNATION)
    );
    let mut changes = Vec::new();
    super::super::source_counter::change_target(
        &engine,
        &TargetRef::Object(object),
        vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
        -5,
        &mut changes,
    )
    .unwrap();
    stage(&mut engine, changes);
    let mut changes = Vec::new();
    plan(
        (&engine).into(),
        &TargetRef::Object(object),
        4,
        &mut changes,
    )
    .unwrap();
    assert!(
        changes.is_empty(),
        "no counters or designation change on an already monstrous object"
    );
}

fn zero_is_monstrosity_and_staged_repetitions_are_noops() {
    let engine = engine(0);
    let object = subject(&engine);
    let mut changes = Vec::new();
    plan(
        (&engine).into(),
        &TargetRef::Object(object),
        0,
        &mut changes,
    )
    .unwrap();
    assert_eq!(changes.len(), 1, "zero still creates a designation");
    plan(
        (&engine).into(),
        &TargetRef::Object(object),
        3,
        &mut changes,
    )
    .unwrap();
    assert_eq!(changes.len(), 1, "later action sees the staged designation");
    assert!(
        matches!(&changes[0], MagicEventKind::ObjectDesignationsChanged {after, ..} if after.iter().any(|d| d.kind == MONSTROUS_DESIGNATION))
    );
}

fn departed_objects_and_nonpermanents_are_not_made_monstrous() {
    let mut engine = engine(0);
    let object = subject(&engine);
    let request = super::super::zone_move::plan(
        &engine,
        &TargetRef::Object(object),
        engine.location(ZoneKind::Hand, Some(PlayerId(1))),
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    assert!(matches!(
        engine.commit_plan(
            meta,
            RulesSource::Rule(RuleTag(70137)),
            BoundaryPlan {
                zone_change_batches: vec![vec![request]],
                ..BoundaryPlan::default()
            }
        ),
        MagicOutcome::Committed(_)
    ));
    let mut changes = Vec::new();
    plan(
        (&engine).into(),
        &TargetRef::Object(object),
        3,
        &mut changes,
    )
    .unwrap();
    assert!(changes.is_empty());
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    plan((&engine).into(), &TargetRef::Object(hand), 3, &mut changes).unwrap();
    assert!(changes.is_empty());
}

fn phasing_preserves_monstrosity_and_zone_changes_reset_it() {
    let mut engine = engine(0);
    let object = subject(&engine);
    apply(&mut engine, 3);
    let changes = super::super::phasing::phase_out_mutations(&engine, &[object]).unwrap();
    stage(&mut engine, changes);
    let mut changes = Vec::new();
    plan(
        (&engine).into(),
        &TargetRef::Object(object),
        4,
        &mut changes,
    )
    .unwrap();
    assert!(changes.is_empty(), "phased-out source is unavailable");
    let changes = super::super::phasing::phase_in_mutations(&engine.state, object, false).unwrap();
    stage(&mut engine, changes);
    let mut changes = Vec::new();
    plan(
        (&engine).into(),
        &TargetRef::Object(object),
        4,
        &mut changes,
    )
    .unwrap();
    assert!(
        changes.is_empty(),
        "phasing preserves the monstrous incarnation"
    );
    let request = super::super::zone_move::plan(
        &engine,
        &TargetRef::Object(object),
        engine.location(ZoneKind::Hand, Some(PlayerId(1))),
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    stage_plan(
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
            .any(|d| d.kind == MONSTROUS_DESIGNATION)
    );
    let request = super::super::zone_move::plan(
        &engine,
        &TargetRef::Object(hand),
        engine.location(ZoneKind::Battlefield, None),
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    stage_plan(
        &mut engine,
        BoundaryPlan {
            zone_change_batches: vec![vec![request]],
            ..BoundaryPlan::default()
        },
    );
    let returned = subject(&engine);
    assert_ne!(returned, object);
    apply(&mut engine, 4);
    assert_eq!(
        engine.state.objects().get(returned).unwrap().counters
            [&super::super::PLUS_ONE_PLUS_ONE_COUNTER]
            .get(),
        4
    );
}

pub(in crate::game) fn assert_lifecycle() {
    counters_do_not_define_monstrosity_and_removing_them_does_not_reset_it();
    zero_is_monstrosity_and_staged_repetitions_are_noops();
    departed_objects_and_nonpermanents_are_not_made_monstrous();
    phasing_preserves_monstrosity_and_zone_changes_reset_it();
}
