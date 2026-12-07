use super::*;
use crate::state::{PhaseKind, TurnPlayer};

pub(super) fn restore(engine: &mut MagicEngine) {
    let restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    assert_eq!(restored.state, engine.state);
    // Restore already replays and compares the complete committed history.
    *engine = restored;
}

fn advance(engine: &mut MagicEngine, command: &mut u64) {
    advance_attacking(engine, command, &[]);
}

fn advance_attacking(engine: &mut MagicEngine, command: &mut u64, attackers: &[ObjectId]) {
    if let Some(player) = engine.priority_holder() {
        pass(engine, player, command);
    } else {
        let combat = engine
            .active_flow()
            .combat
            .as_ref()
            .expect("combat declaration");
        let defender = combat.defending_players[0];
        match engine.active_flow().turn.step {
            Some(StepKind::DeclareAttackers) => {
                let active = engine.active_player().expect("attacker exists");
                submit(
                    engine,
                    active,
                    command,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: attackers.to_vec(),
                        defender,
                        bands: Vec::new(),
                    },
                );
            }
            Some(StepKind::DeclareBlockers) => {
                submit(
                    engine,
                    defender,
                    command,
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                );
            }
            step => panic!("unexpected input: {step:?}"),
        }
    }
}

pub(super) fn finish_turn(engine: &mut MagicEngine, command: &mut u64) {
    let turn = engine.active_flow().turn.turn;
    for _ in 0..80 {
        if engine.active_flow().turn.turn != turn {
            // These cases prove turn deadlines. The phase matrix restores at
            // each departure; keep routine priority passes out of the replay
            // matrix instead of rechecking every growing history prefix.
            restore(engine);
            return;
        }
        advance(engine, command);
    }
    panic!("turn did not finish");
}

pub(super) fn upkeep_fixture(engine: &mut MagicEngine, command: &mut u64) {
    // Payment/resolution matrices need an upkeep trigger, not a combat trace.
    // Replay the short boundary prefix once before starting their history.
    assert!(engine.in_flight.is_none());
    assert!(engine.active_flow().stack.resolving.is_none());
    let before = engine.active_flow().turn.clone();
    let mut after = before.clone();
    after.phase = PhaseKind::Ending;
    after.step = Some(StepKind::End);
    fixture(
        engine,
        vec![MagicEventKind::TurnChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before,
            after,
        }],
    );
    finish_turn(engine, command);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    assert!(engine.in_flight.is_none());
    assert!(engine.active_flow().stack.resolving.is_none());
    reset(engine);
}

#[test]
fn active_departure_continues_every_remaining_phase_without_drawing_or_attacking() {
    for (phase, step) in [
        (PhaseKind::Beginning, Some(StepKind::Upkeep)),
        (PhaseKind::Beginning, Some(StepKind::Draw)),
        (PhaseKind::PrecombatMain, None),
        (PhaseKind::Combat, Some(StepKind::BeginningOfCombat)),
        (PhaseKind::Combat, Some(StepKind::DeclareAttackers)),
        (PhaseKind::Combat, Some(StepKind::CombatDamage)),
        (PhaseKind::Ending, Some(StepKind::End)),
    ] {
        let mut engine = engine();
        // With no attacker the combat damage step is skipped.
        let attackers = (step == Some(StepKind::CombatDamage))
            .then(|| permanent(&mut engine, PlayerId(1), PlayerId(1), BEARS))
            .into_iter()
            .collect::<Vec<_>>();
        let mut turn = engine.active_flow().turn.clone();
        turn.ordinal = 2;
        turn.phase = PhaseKind::Beginning;
        turn.step = Some(StepKind::Upkeep);
        turn.started_at = engine.state.next_timestamp;
        std::sync::Arc::make_mut(&mut turn.player_turn_starts).insert(PlayerId(1), turn.started_at);
        let event = MagicEventKind::TurnChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before: engine.active_flow().turn.clone(),
            after: turn,
        };
        fixture(&mut engine, vec![event]);
        let mut command = 1;
        for _ in 0..60 {
            let turn = &engine.active_flow().turn;
            if (turn.phase, turn.step) == (phase, step) {
                break;
            }
            advance_attacking(&mut engine, &mut command, &attackers);
        }
        assert_eq!(
            (
                engine.active_flow().turn.phase,
                engine.active_flow().turn.step
            ),
            (phase, step)
        );
        let before_turn = engine.active_flow().turn.clone();
        let survivor_hand = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))
            .len();
        restored_concession(&mut engine, PlayerId(1), command);
        command += 1;
        assert_eq!(engine.active_player(), None);
        assert_eq!(
            engine.active_flow().turn.player,
            TurnPlayer::Departed(PlayerId(1))
        );
        assert_eq!(engine.active_flow().turn.turn, before_turn.turn);
        assert_eq!(engine.active_flow().turn.phase, before_turn.phase);
        assert_eq!(engine.active_flow().turn.step, before_turn.step);
        assert_eq!(engine.project(PlayerId(2)).turn.active_player, None);
        finish_turn(&mut engine, &mut command);
        assert_eq!(engine.active_player(), Some(PlayerId(2)));
        assert_eq!(engine.active_flow().turn.ordinal, 3);
        assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))
                .len(),
            survivor_hand
        );
    }
}

#[test]
fn active_departure_during_an_extra_turn_retains_priority_order_and_the_normal_cursor() {
    let mut engine = engine_with_players(&[PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]);
    let source = permanent(&mut engine, PlayerId(3), PlayerId(3), RELIC);
    let mut turn = engine.active_flow().turn.clone();
    crate::game::turn::push_extra_turn(
        &mut turn,
        ObjectReference::Live(source),
        PlayerId(2),
        engine.state.next_timestamp,
    );
    let event = MagicEventKind::TurnChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: engine.active_flow().turn.clone(),
        after: turn,
    };
    fixture(&mut engine, vec![event]);
    let mut command = 1;
    finish_turn(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    assert_eq!(engine.active_flow().turn.normal_turn_player, PlayerId(1));
    restored_concession(&mut engine, PlayerId(2), command);
    command += 1;
    assert_eq!(engine.priority_starter(), PlayerId(3));
    assert_eq!(
        engine.players_in_apnap_order(),
        vec![PlayerId(3), PlayerId(4), PlayerId(1)]
    );
    submit(
        &mut engine,
        PlayerId(3),
        &mut command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    for player in [PlayerId(3), PlayerId(4), PlayerId(1)] {
        assert_eq!(engine.priority_holder(), Some(player));
        pass(&mut engine, player, &mut command);
        restore(&mut engine);
    }
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine.player(PlayerId(3)).unwrap().turn_usage.cards_drawn,
        1_i64.into()
    );
    assert_eq!(engine.priority_holder(), Some(PlayerId(3)));
    finish_turn(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(PlayerId(3)));
    assert_eq!(engine.active_flow().turn.normal_turn_player, PlayerId(3));
}

#[test]
fn end_step_triggers_use_the_departed_turns_apnap_order_and_resolve_after_restore() {
    let mut engine = engine_with_hand(
        &[PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)],
        &[END_CLOCK],
    );
    for player in [PlayerId(1), PlayerId(3), PlayerId(4)] {
        permanent(&mut engine, player, player, END_CLOCK);
    }
    let before = engine.active_flow().turn.clone();
    let mut after = before.clone();
    after.player = TurnPlayer::Active(PlayerId(2));
    std::sync::Arc::make_mut(&mut after.player_turn_starts).insert(PlayerId(2), after.started_at);
    after.phase = PhaseKind::PostcombatMain;
    let holder = PlayerId(2);
    let events = vec![
        MagicEventKind::TurnChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before,
            after,
        },
        MagicEventKind::PriorityChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before: engine.active_flow().priority.clone(),
            after: PriorityState::Window {
                holder,
                started_with: holder,
                passed: Vec::new(),
                revision: engine.state.revision,
            },
        },
    ];
    fixture(&mut engine, events);
    let mut command = 1;
    restored_concession(&mut engine, holder, command);
    command += 1;
    for player in [PlayerId(3), PlayerId(4), PlayerId(1)] {
        pass(&mut engine, player, &mut command);
    }
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::End));
    assert_eq!(
        engine
            .stack_objects()
            .iter()
            .map(|object| engine.controller(*object).unwrap())
            .collect::<Vec<_>>(),
        vec![PlayerId(3), PlayerId(4), PlayerId(1)]
    );
    restore(&mut engine);
    for remaining in (0..3).rev() {
        for player in [PlayerId(3), PlayerId(4), PlayerId(1)] {
            pass(&mut engine, player, &mut command);
            restore(&mut engine);
        }
        assert_eq!(engine.stack_objects().len(), remaining);
        assert_eq!(engine.priority_holder(), Some(PlayerId(3)));
        assert_eq!(engine.active_player(), None);
    }
}
