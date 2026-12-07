use super::*;
use crate::state::{
    DamageState, ModeId, PermanentState, RegionPlacement, ZoneChangeContext, ZoneChangeRequest,
    propose_zone_changes,
};
use vizier_core::CheckedI64;

const BANNER: &str = "b18b9869-8490-4875-a5bb-484c3299f2c5";
const BLUE: &str = "00000000-0000-4000-8000-000000000971";
const WHITE: &str = "00000000-0000-4000-8000-000000000972";
const PAINT_WHITE: &str = "00000000-0000-4000-8000-000000000973";
const PAINT_BLUE: &str = "00000000-0000-4000-8000-000000000974";

fn engine() -> MagicEngine {
    let banner = include_str!("../../../../fixtures/cards/sets/ARN/candidates.jsonl")
        .lines()
        .find(|line| line.contains(BANNER))
        .expect("Jihad candidate");
    let source = [
        banner,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000971","name":"Blue Relic","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature","colors":["U"],"power":"1","toughness":"3"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000972","name":"White Soldier","layout":"normal","mana_cost":"{0}","type_line":"Creature","colors":["W"],"power":"2","toughness":"3"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000973","name":"White Painter","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target spell or permanent becomes white."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000974","name":"Blue Painter","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target spell or permanent becomes blue."}"#,
    ].join("\n");
    let pack = CardPack::from_json_lines(&source).expect("condition pack");
    let cards = [BANNER, BLUE, WHITE, PAINT_WHITE, PAINT_BLUE]
        .map(|id| pack.id_for_oracle(id).expect("definition"))
        .to_vec();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"permanent-set---"),
        [98; 32],
        pack,
        [(PlayerId(1), cards.clone()), (PlayerId(2), cards)],
        5,
    )
    .expect("condition engine");
    for player in engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root")
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    put_permanents(&mut engine);
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    engine
}

fn put_permanents(engine: &mut MagicEngine) {
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let timestamp = engine.state.next_timestamp;
    let requests = [
        (PlayerId(2), BLUE),
        (PlayerId(1), WHITE),
        (PlayerId(2), WHITE),
    ]
    .map(|(player, oracle)| {
        ZoneChangeRequest::move_to(
            object_in(engine, Some(player), ZoneKind::Hand, oracle),
            engine.state.root_game,
            battlefield,
            RegionPlacement::Top,
            ObjectRole::Permanent(PermanentState {
                base_controller: player,
                controlled_since: timestamp,
                tapped: false,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: DamageState {
                    marked: CheckedI64::ZERO,
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            }),
        )
    });
    let batch = propose_zone_changes(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &requests,
    )
    .expect("setup");
    let outcome = engine.commit(
        meta(engine, PlayerId(1), 0),
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    committed(&outcome);
}

fn restore(engine: &MagicEngine) -> MagicEngine {
    MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
        .expect("restore")
}

fn choose_entry(engine: &mut MagicEngine, command: &mut u64) {
    let object = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, BANNER);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object },
    );
    pass(engine, PlayerId(1), command);
    let outcome = engine.submit(
        meta(engine, PlayerId(2), *command),
        MagicCommand::PassPriority,
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedModes(_)),
        "{outcome:?}"
    );
    let pending = engine.in_flight.as_ref().expect("color").clone();
    let meta = super::meta(engine, PlayerId(1), *command);
    let choose_color = MagicCommand::ChooseModes {
        decision_id: pending.decision,
        decision_revision: pending.decision_revision,
        modes: vec![ModeId(2)],
    };
    let mut restored = restore(engine);
    restored.set_execution_mode(ExecutionMode::Production);
    let outcome = engine.submit(meta, choose_color.clone());
    assert_eq!(restored.submit(meta, choose_color), outcome);
    assert_eq!(restored.state, engine.state);
    let MagicOutcome::Suspended(opponent) = outcome else {
        panic!("opponent decision");
    };
    let choose_opponent = opponent
        .choose_single(Target::Player(PlayerId(2)))
        .expect("opponent");
    let mut restored = restore(engine);
    restored.set_execution_mode(ExecutionMode::Production);
    let outcome = engine.submit(meta, choose_opponent.clone());
    assert_eq!(restored.submit(meta, choose_opponent), outcome);
    committed(&outcome);
    assert_eq!(restored.state, engine.state);
    *command += 1;
}

fn paint(engine: &mut MagicEngine, command: &mut u64, oracle: &str, target: ObjectId) {
    let object = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
    cast_target(engine, PlayerId(1), command, object, Target::Object(target));
    pass(engine, PlayerId(1), command);
    pass(engine, PlayerId(2), command);
}

#[test]
fn chosen_permanent_condition_restores_replays_and_only_observes_trigger_creation() {
    crate::game::storied::tests::counts_distinct_qualifiers_requires_keyword_and_keeps_story_after_departures();
    crate::game::storied::tests::counts_current_control_and_ignores_phased_out_permanents();
    crate::game::storied::tests::story_public_roots_keep_player_fact_and_reject_forgery();
    crate::game::storied_player_view_tests::story_views_roundtrip_initial_payment_acquisition_and_departure();
    super::metalcraft::artifact_threshold_counts_source_and_tracks_control_phasing_and_departure();
    crate::game::ascend::tests::threshold_is_controlled_permanents_and_blessing_survives_departures_and_checkpoint();
    crate::game::ascend::tests::spell_ascend_grants_once_without_a_permanent_keyword();
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    choose_entry(&mut engine, &mut command);
    let banner = object_in(&engine, None, ZoneKind::Battlefield, BANNER);
    let blue = object_in(&engine, None, ZoneKind::Battlefield, BLUE);
    for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        if engine.card_definition(*object) == engine.pack.id_for_oracle(WHITE) {
            assert_eq!(
                engine
                    .current_characteristics(*object)
                    .expect("white")
                    .power,
                Some(CheckedI64::new(4))
            );
        }
    }
    assert!(engine.stack_objects().is_empty());
    paint(&mut engine, &mut command, PAINT_WHITE, blue);
    assert_eq!(engine.stack_objects().len(), 1, "one absence trigger");
    // Retiring a countered stack ability must reopen state-trigger discovery.
    // No counter-ability card is required to exercise this reducer boundary.
    let first_trigger = engine.stack_objects()[0];
    let retirement = propose_zone_changes(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &[ZoneChangeRequest::retire(first_trigger)],
    )
    .expect("countered trigger retirement");
    let outcome = engine.commit_with_state_based(
        meta(&engine, PlayerId(1), command),
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::ZoneChanged(retirement)],
        PlayerId(1),
    );
    committed(&outcome);
    command += 1;
    assert_eq!(engine.stack_objects().len(), 1, "condition triggers again");
    assert_ne!(engine.stack_objects()[0], first_trigger);
    let pending_trigger = engine.stack_objects()[0];
    let mut restored = restore(&engine);
    restored.set_execution_mode(ExecutionMode::Production);
    let mut restored_command = command;
    paint(&mut restored, &mut restored_command, PAINT_BLUE, blue);
    paint(&mut engine, &mut command, PAINT_BLUE, blue);
    assert_eq!(restored.state, engine.state);
    assert_eq!(
        engine.stack_objects(),
        &[pending_trigger],
        "no duplicate trigger"
    );
    engine = restore(&engine);
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    assert!(
        !engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .contains(&banner)
    );
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
    assert_eq!(restore(&engine).state, engine.state);
}
