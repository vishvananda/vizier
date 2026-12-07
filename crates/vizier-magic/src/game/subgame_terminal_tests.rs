use super::*;
use crate::state::{EndReason, GameInstanceStatus, MatchStatus, WinLossDraw};

#[test]
fn a_completed_child_does_not_stack_its_first_upkeep_triggers() {
    const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000904","name":"Subgame Upkeep","layout":"normal","mana_cost":"{U}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, sacrifice this enchantment unless you pay {U}."}"#;
    for terminal in [false, true] {
        let pack = isolated_pack(SOURCE);
        let definition = pack
            .id_for_oracle("00000000-0000-4000-8000-000000000904")
            .unwrap();
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"subgame-upkeep01"),
            [32; 32],
            pack,
            [
                (PlayerId(1), vec![definition]),
                (PlayerId(2), vec![definition]),
            ],
            1,
        )
        .expect("engine");
        let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
        let child = select_child(&mut engine);
        move_card(&mut engine, source, ZoneKind::Battlefield);
        let game = engine.state.instances.get_mut(child.game).unwrap();
        let flow = game.flows.get_mut(child.flow).unwrap();
        flow.turn.phase = crate::state::PhaseKind::Beginning;
        flow.turn.step = Some(crate::state::StepKind::Untap);
        flow.priority = PriorityState::Unavailable;
        if terminal {
            game.players
                .get_mut(&PlayerId(2))
                .unwrap()
                .failed_draw_attempts = 1;
        }
        reset_history(&mut engine);
        committed(&engine.submit(meta(&engine, PlayerId(1), 1), MagicCommand::KeepOpeningHand));
        assert_eq!(
            engine.state.active_instance().status,
            GameInstanceStatus::Running
        );
        committed(&engine.submit(meta(&engine, PlayerId(2), 2), MagicCommand::KeepOpeningHand));
        let queued_trigger = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .any(|event| {
                matches!(&event.kind,
                MagicEventKind::PendingTriggersChanged { after, .. } if !after.is_empty())
            });
        assert_eq!(queued_trigger, !terminal);
        assert_eq!(
            matches!(
                engine.state.active_instance().status,
                GameInstanceStatus::Complete { .. }
            ),
            terminal
        );
        assert_eq!(engine.state.status(), &MatchStatus::InProgress);
        let replay =
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("upkeep replay");
        assert_eq!(replay, engine.state);
    }
}

#[test]
fn moving_a_suspended_physical_spell_keeps_its_logical_resolution() {
    let mut engine = engine();
    let parent = engine.state.active_flow_address();
    engine
        .state
        .instances
        .get_mut(parent.game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SOLDIER);
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::CastSpell { object: card },
    ));
    let spell = object_in(&engine, None, ZoneKind::Stack, SOLDIER);
    let ObjectRole::Spell(spell_state) = &engine.state.objects().get(spell).unwrap().role else {
        panic!("physical spell")
    };
    let program = spell_state.program;
    let choices = spell_state.choices.clone();
    let started = engine.state.next_timestamp;
    let stack = &mut engine
        .state
        .instances
        .get_mut(parent.game)
        .unwrap()
        .flows
        .get_mut(parent.flow)
        .unwrap()
        .stack;
    stack.resolving = Some(ObjectReference::Live(spell));
    stack.resolving_since = Some(started);
    stack.resolving_draw_floor = Some(0);
    let child = select_child(&mut engine);
    let continuation_id = engine
        .state
        .instances
        .get(child.game)
        .unwrap()
        .parent
        .as_ref()
        .unwrap()
        .continuation;
    engine
        .state
        .instances
        .get_mut(parent.game)
        .unwrap()
        .execution = crate::state::ExecutionState::SuspendedBySubgame {
        flow: parent.flow,
        child: child.game,
        source: ObjectReference::Live(spell),
        controller: PlayerId(1),
        result_players: vizier_content_magic::SubgameResultPlayers::Nonwinners,
        continuation: Box::new(crate::state::ContinuationState {
            id: continuation_id,
            program,
            instruction: 0,
            frames: Vec::new(),
            registers: Vec::new(),
            live_objects: vec![spell],
            semantic_work: 0,
            choices: Some(choices),
        }),
    };
    engine.state.validate().expect("suspended physical spell");
    reset_history(&mut engine);
    let initial = engine.state.clone();
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            spell,
            child.game,
            engine.location(ZoneKind::Hand, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .expect("parent stack to child hand");
    let last_known = batch.transitions[0].last_known.id;
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 2),
        RulesSource::Rule(RuleTag(729)),
        vec![MagicEventKind::ZoneChanged(batch)],
    ));
    let parent_state = engine.state.instances.get(parent.game).unwrap();
    assert_eq!(
        parent_state.flows.get(parent.flow).unwrap().stack.resolving,
        None
    );
    let crate::state::ExecutionState::SuspendedBySubgame {
        source,
        continuation,
        ..
    } = &parent_state.execution
    else {
        panic!("lost suspended instructions")
    };
    assert_eq!(*source, ObjectReference::LastKnown(last_known));
    assert_eq!(continuation.program, program);
    assert!(continuation.live_objects.is_empty());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .len(),
        1
    );
    engine
        .state
        .validate()
        .expect("valid parent without physical spell");
    let replay =
        MagicEngine::production_replay(initial, engine.batches()).expect("departure replay");
    assert_eq!(replay, engine.state);
}

#[test]
fn child_life_loss_and_empty_draw_complete_only_the_selected_game() {
    for (loser, empty_draw) in [(PlayerId(1), false), (PlayerId(2), true)] {
        let mut engine = engine();
        let child = select_child(&mut engine);
        let player = engine
            .state
            .instances
            .get_mut(child.game)
            .unwrap()
            .players
            .get_mut(&loser)
            .unwrap();
        if empty_draw {
            player.failed_draw_attempts = 1;
        } else {
            player.life = GameInt::ZERO;
        }
        reset_history(&mut engine);
        let initial = engine.state.clone();
        let parent = engine.state.root_instance().clone();
        let outcome = engine.submit(meta(&engine, PlayerId(1), 1), MagicCommand::PassPriority);
        committed(&outcome);
        let GameInstanceStatus::Complete {
            event,
            outcomes,
            reason,
        } = &engine.state.active_instance().status
        else {
            panic!("child did not finish: {outcome:?}");
        };
        assert_eq!(
            *reason,
            if empty_draw {
                EndReason::EmptyLibrary
            } else {
                EndReason::LifeTotal
            }
        );
        assert!(outcomes.iter().all(|outcome| outcome.result
            == if outcome.player == loser {
                WinLossDraw::Loss
            } else {
                WinLossDraw::Win
            }));
        let terminal_event = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .find(|event| matches!(event.kind, MagicEventKind::GameInstanceStatusChanged { .. }))
            .expect("child completion event");
        assert_eq!(*event, terminal_event.sequence);
        assert_eq!(engine.state.status(), &MatchStatus::InProgress);
        assert_eq!(engine.state.root_instance(), &parent);
        assert_eq!(engine.active_flow().priority, PriorityState::Unavailable);
        assert!(
            crate::game::state_based::mutations(
                &engine.state,
                crate::game::query_environment::RulesEnvironment::new(
                    &engine.pack,
                    &crate::game::command::characteristic_rules(&engine.pack),
                    None,
                ),
                true,
            )
            .expect("completed child fixpoint")
            .is_empty()
        );
        assert!(matches!(
            engine.submit(meta(&engine, PlayerId(1), 2), MagicCommand::PassPriority),
            MagicOutcome::Rejected(CommandRejection::GameEnded)
        ));
        let replay = MagicEngine::production_replay(initial, engine.batches()).expect("replay");
        assert_eq!(replay, engine.state);
    }
}

#[test]
fn simultaneous_child_losses_are_a_draw_and_concession_is_local() {
    for concession in [false, true] {
        let mut engine = engine();
        let child = select_child(&mut engine);
        let game = engine.state.instances.get_mut(child.game).unwrap();
        if !concession {
            for player in game.players.values_mut() {
                player.life = GameInt::ZERO;
            }
        }
        reset_history(&mut engine);
        let outcome = if concession {
            engine.submit(meta(&engine, PlayerId(2), 1), MagicCommand::Concede)
        } else {
            engine.submit(meta(&engine, PlayerId(1), 1), MagicCommand::PassPriority)
        };
        committed(&outcome);
        let GameInstanceStatus::Complete {
            outcomes, reason, ..
        } = &engine.state.active_instance().status
        else {
            panic!("child completion");
        };
        if concession {
            assert_eq!(*reason, EndReason::Concession);
            assert!(
                outcomes
                    .iter()
                    .any(|outcome| outcome.player == PlayerId(1)
                        && outcome.result == WinLossDraw::Win)
            );
        } else {
            assert!(
                outcomes
                    .iter()
                    .all(|outcome| outcome.result == WinLossDraw::Draw)
            );
        }
        assert_eq!(engine.state.status(), &MatchStatus::InProgress);
        let replay =
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("replay terminal result");
        assert_eq!(replay, engine.state);
    }
}

#[test]
fn a_concession_during_opening_does_not_apply_first_upkeep_losses_early() {
    for in_child in [false, true] {
        let mut engine = engine();
        let address = if in_child {
            select_child(&mut engine)
        } else {
            engine.state.active_flow_address()
        };
        let game = engine.state.instances.get_mut(address.game).unwrap();
        let flow = game.flows.get_mut(address.flow).unwrap();
        flow.turn.ordinal = 1;
        flow.turn.phase = crate::state::PhaseKind::Beginning;
        flow.turn.step = Some(crate::state::StepKind::Untap);
        flow.priority = PriorityState::Unavailable;
        for player in game.players.values_mut() {
            player.opening_hand.status = crate::state::OpeningHandStatus::Deciding;
            player.failed_draw_attempts = 1;
            player.life = GameInt::ZERO;
        }
        game.players
            .get_mut(&PlayerId(1))
            .unwrap()
            .opening_hand
            .status = crate::state::OpeningHandStatus::Kept;
        reset_history(&mut engine);
        assert!(
            crate::game::state_based::mutations(&engine.state, engine.query_environment(), true,)
                .unwrap()
                .is_empty()
        );
        let outcome = engine.submit(meta(&engine, PlayerId(2), 1), MagicCommand::Concede);
        committed(&outcome);
        let (outcomes, reason) = if in_child {
            assert_eq!(engine.state.status(), &MatchStatus::InProgress);
            let GameInstanceStatus::Complete {
                outcomes, reason, ..
            } = &engine.state.active_instance().status
            else {
                panic!("child complete")
            };
            (outcomes, reason)
        } else {
            let MatchStatus::Ended {
                outcomes, reason, ..
            } = engine.state.status()
            else {
                panic!("match ended")
            };
            (outcomes, reason)
        };
        assert_eq!(*reason, EndReason::Concession);
        assert!(
            outcomes
                .iter()
                .any(|outcome| outcome.player == PlayerId(1) && outcome.result == WinLossDraw::Win)
        );
        assert!(outcomes.iter().any(|outcome| outcome.player == PlayerId(2)
            && outcome.result == WinLossDraw::Loss));
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .unwrap(),
            engine.state
        );
    }
}
