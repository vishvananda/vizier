use super::{
    MagicEngine, MagicOutcome,
    test_support::{self, Driver},
};
use crate::state::{MagicEventKind, ObjectRole, PlayerSpeed, RulesSource, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-0000-0000-000000009091";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

pub(super) fn board() -> (MagicEngine, Driver, vizier_core::ObjectId) {
    let generic = r#"{"oracle_id":"00000000-0000-0000-0000-000000009091","name":"Generic Engine","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"Start your engines!"}"#;
    let cards = format!("{}\n{generic}", test_support::CARDS);
    let (mut engine, _, mut driver, objects, _) =
        test_support::setup_battlefield(MatchId([91; 16]), &cards, &[SUBJECT], &[]);
    driver.enter_main(&mut engine);
    assert_eq!(engine.player(A).unwrap().speed.value, 1);
    assert_eq!(engine.player(B).unwrap().speed.value, 0);
    (engine, driver, objects[0])
}

fn change(engine: &mut MagicEngine, driver: &mut Driver, events: Vec<MagicEventKind>) {
    let starter = engine.priority_starter();
    let result = engine.commit_with_state_based(
        driver.meta(engine, starter),
        RulesSource::Rule(super::speed::RULE),
        events,
        starter,
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    driver.next_command += 1;
}

pub(super) fn lose(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId) {
    let before = engine.player(player).unwrap().life;
    let event = MagicEventKind::LifeChanged {
        game: engine.state.root_game,
        player,
        before,
        after: before.checked_sub(1_i64.into()).unwrap(),
    };
    change(engine, driver, vec![event]);
}

pub(super) fn sourceless_speed_survives_departure_and_triggers_once_each_own_turn() {
    super::initiative_tests::taking_retaking_and_transfer_keep_independent_dungeon_progress();
    let (mut engine, mut driver, source) = board();
    test_support::move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(A),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    lose(&mut engine, &mut driver, A);
    assert!(engine.stack_objects().is_empty());
    lose(&mut engine, &mut driver, B);
    assert_eq!(engine.stack_objects().len(), 1);
    let trigger = engine.stack_objects()[0];
    assert!(matches!(
        engine.rules_query().object(trigger).unwrap().role,
        ObjectRole::InherentAbility(_)
    ));
    assert!(engine.card_definition(trigger).is_none());
    assert_eq!(engine.player(A).unwrap().speed.value, 1);
    for viewer in [A, B] {
        let view = engine.project(viewer);
        let player = view.players.iter().find(|player| player.id == A).unwrap();
        assert_eq!(player.speed, 1);
        assert!(player.speed_increase_triggered);
        let stacked = view
            .stack
            .iter()
            .find(|ability| {
                ability.object_kind == Some(crate::VisibleStackObjectKind::TriggeredAbility)
            })
            .unwrap();
        assert!(stacked.source.is_none());
        assert!(stacked.definition.is_none());
    }
    let restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    assert_eq!(restored.state, engine.state);
    lose(&mut engine, &mut driver, B);
    assert_eq!(engine.stack_objects(), vec![trigger]);
    driver.resolve(&mut engine);
    assert_eq!(engine.player(A).unwrap().speed.value, 2);
    lose(&mut engine, &mut driver, B);
    assert!(engine.stack_objects().is_empty());
    driver.finish_turn(&mut engine);
    lose(&mut engine, &mut driver, B);
    assert!(
        engine.stack_objects().is_empty(),
        "opponent turn is a near miss"
    );
    driver.finish_turn(&mut engine);
    lose(&mut engine, &mut driver, B);
    driver.resolve(&mut engine);
    assert_eq!(engine.player(A).unwrap().speed.value, 3);
}

pub(super) fn countered_inherent_trigger_does_not_retrigger_and_speed_caps_at_four() {
    let (mut engine, mut driver, _) = board();
    lose(&mut engine, &mut driver, B);
    let trigger = engine.stack_objects()[0];
    let result = engine.commit_with_state_based_plan(
        driver.meta(&engine, A),
        RulesSource::Rule(super::speed::RULE),
        super::command::BoundaryPlan {
            zone_change_batches: vec![vec![crate::state::ZoneChangeRequest::retire(trigger)]],
            ..Default::default()
        },
        A,
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    driver.next_command += 1;
    lose(&mut engine, &mut driver, B);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(engine.player(A).unwrap().speed.value, 1);
    let before = engine.player(A).unwrap().speed;
    let event = MagicEventKind::SpeedChanged {
        game: engine.state.root_game,
        player: A,
        before,
        after: PlayerSpeed {
            value: 3,
            triggered_turn: None,
        },
    };
    change(&mut engine, &mut driver, vec![event]);
    lose(&mut engine, &mut driver, B);
    driver.resolve(&mut engine);
    assert_eq!(engine.player(A).unwrap().speed.value, 4);
    lose(&mut engine, &mut driver, B);
    assert!(engine.stack_objects().is_empty());
    let restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    assert_eq!(restored.state, engine.state);
}

#[test]
fn infect_damage_does_not_increase_speed_but_mixed_life_loss_does() {
    use crate::state::{
        DamageEvent, DamageRecipient, DamageSourceAssignment, InfectDamage, ObjectReference,
    };
    let (mut engine, mut driver, source) = board();
    let recipient = DamageRecipient::Player {
        game: engine.state.active_game_id(),
        player: B,
        amount: 1.into(),
    };
    let poison = DamageSourceAssignment {
        source: ObjectReference::Live(source),
        combat: false,
        deathtouch: false,
        infect: Some(InfectDamage {
            creatures_only: false,
            creatures: vec![],
            ..Default::default()
        }),
        recipients: vec![recipient],
        exceptions: crate::state::DamageExceptions::default(),
    };
    change(
        &mut engine,
        &mut driver,
        vec![MagicEventKind::DamageDealt(DamageEvent {
            results: Vec::new(),
            assignments: vec![poison.clone()],
            prevention: vec![],
        })],
    );
    assert_eq!(engine.player(B).unwrap().life.get(), 20);
    assert_eq!(
        engine.player(B).unwrap().counters[&super::super::POISON_COUNTER].get(),
        1
    );
    assert_eq!(engine.player(A).unwrap().speed.value, 1);
    assert_eq!(engine.player(A).unwrap().speed.triggered_turn, None);
    assert!(engine.stack_objects().is_empty());
    let mut ordinary = poison.clone();
    ordinary.infect = None;
    change(
        &mut engine,
        &mut driver,
        vec![MagicEventKind::DamageDealt(DamageEvent {
            results: Vec::new(),
            assignments: vec![poison, ordinary],
            prevention: vec![],
        })],
    );
    assert_eq!(engine.player(B).unwrap().life.get(), 19);
    assert_eq!(engine.stack_objects().len(), 1);
    driver.resolve(&mut engine);
    assert_eq!(engine.player(A).unwrap().speed.value, 2);
}
