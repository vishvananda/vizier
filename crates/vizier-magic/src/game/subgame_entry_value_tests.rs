use super::*;
use crate::game::tests::entry_values::answer;
use crate::state::{CHOSEN_COLOR_DESIGNATION, CHOSEN_PLAYER_DESIGNATION, Color, TypedValue};

const PRISM: &str = "00000000-0000-4000-8000-000000000988";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000988","name":"Child Prism","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"As this artifact enters, choose a color, an opponent, and a color."}"#;

fn pending() -> (MagicEngine, u64) {
    let mut engine = engine_with_source([10, 10], [PRISM, FOREST], SOURCE);
    let mut command = 1;
    start(&mut engine, &mut command);
    keep_opening(&mut engine, &mut command);
    super::super::nested::enter_main(&mut engine, &mut command, PlayerId(1));
    let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, PRISM);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: card },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    assert!(matches!(
        engine.submit(
            meta(&engine, PlayerId(2), command),
            MagicCommand::PassPriority
        ),
        MagicOutcome::SuspendedModes(_)
    ));
    (engine, command + 1)
}

#[test]
fn child_entry_values_restore_each_answer_without_changing_the_parent() {
    let (mut engine, _) = pending();
    let child = engine.state.active_game_id();
    let parent = engine
        .state
        .instances
        .get(engine.state.root_game)
        .unwrap()
        .clone();
    for index in 0..3 {
        let mut restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .expect("restore ordered child entry");
        restored.set_execution_mode(crate::ExecutionMode::Production);
        let (meta, answer) = answer(&engine, 3);
        let outcome = engine.submit(meta, answer.clone());
        assert_eq!(restored.submit(meta, answer.clone()), outcome);
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        let after = engine.serialization_record();
        assert_eq!(engine.submit(meta, answer), outcome);
        assert_eq!(engine.serialization_record(), after);
        assert_eq!(engine.state.active_game_id(), child);
        assert_eq!(
            engine.state.instances.get(engine.state.root_game),
            Some(&parent)
        );
        assert_eq!(engine.in_flight.is_some(), index < 2);
    }
    let permanent = object_in(&engine, None, ZoneKind::Battlefield, PRISM);
    let object = engine.state.objects().get(permanent).unwrap();
    assert_eq!(object.game, child);
    let choices = object
        .designations
        .iter()
        .map(|value| (value.kind, value.slot, value.value.clone()))
        .collect::<Vec<_>>();
    assert_eq!(choices.len(), 3);
    for expected in [
        (CHOSEN_COLOR_DESIGNATION, 0, TypedValue::Color(Color::Black)),
        (CHOSEN_COLOR_DESIGNATION, 1, TypedValue::Color(Color::Black)),
        (
            CHOSEN_PLAYER_DESIGNATION,
            0,
            TypedValue::Player(PlayerId(2)),
        ),
    ] {
        assert!(choices.contains(&expected));
    }
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn child_concession_cancels_each_entry_prefix_and_returns_the_unentered_card() {
    for loser in [PlayerId(1), PlayerId(2)] {
        for prefix in 0..3 {
            let (mut engine, command) = pending();
            for _ in 0..prefix {
                let (meta, answer) = answer(&engine, 3);
                assert!(matches!(
                    engine.submit(meta, answer),
                    MagicOutcome::Suspended(_) | MagicOutcome::SuspendedModes(_)
                ));
            }
            let cursor = engine.in_flight.as_ref().unwrap();
            let original = engine.idempotency[&(cursor.meta.actor, cursor.meta.command_id)].clone();
            let source = engine.state.objects().get(cursor.subject.object()).unwrap();
            let component = source.representation.card_like().unwrap().components()[0];
            let (stale_meta, stale_answer) = answer(&engine, 3);
            concede_after_restore(&mut engine, loser, command);
            assert_eq!(
                engine.submit(original.meta, original.command),
                MagicOutcome::DecisionAborted
            );
            let state = engine.state.clone();
            assert!(matches!(
                engine.submit(stale_meta, stale_answer),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(engine.state, state);
            let returned = engine
                .state
                .components
                .get(component)
                .unwrap()
                .current_object
                .unwrap();
            let object = engine.state.objects().get(returned).unwrap();
            assert_eq!(object.game, engine.state.root_game);
            assert_eq!(
                object.location,
                engine.location(ZoneKind::Library, Some(PlayerId(1)))
            );
            assert!(object.designations.is_empty());
        }
    }
}
