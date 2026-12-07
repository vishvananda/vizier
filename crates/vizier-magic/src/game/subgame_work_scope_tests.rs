use super::*;
use crate::EngineFault;
use crate::state::{FlowAddress, FlowId, GameInstanceId};

fn wrong_addresses(address: FlowAddress, other: FlowAddress) -> [FlowAddress; 4] {
    [
        other,
        FlowAddress {
            game: GameInstanceId::from_index(99),
            ..address
        },
        FlowAddress {
            flow: FlowId::from_parts(address.flow.slot, address.flow.generation + 1),
            ..address
        },
        FlowAddress {
            flow: FlowId::from_parts(99, 1),
            ..address
        },
    ]
}

fn parent_address(engine: &MagicEngine) -> FlowAddress {
    let parent = engine.state.active_instance().parent.as_ref().unwrap();
    FlowAddress {
        game: parent.game,
        flow: parent.flow,
    }
}

fn assert_decision_scope(engine: &MagicEngine) {
    let record = engine.serialization_record();
    let pending = record.in_flight.as_ref().unwrap();
    let address = engine.state.active_flow_address();
    let parent = parent_address(engine);
    assert_eq!(pending.address, address);
    assert_eq!(
        pending.address.flow, parent.flow,
        "flow IDs collide across games"
    );
    assert_eq!(pending.validate_fence_in(engine), Ok(()));
    assert_eq!(engine.validate_in_flight(), Ok(()));
    for wrong in wrong_addresses(address, parent) {
        let mut corrupt = record.clone();
        let action = corrupt.in_flight.as_mut().unwrap();
        action.address = wrong;
        action.refresh_hash();
        assert_ne!(action.resume_hash, pending.resume_hash, "scope is hashed");
        assert_eq!(
            action.validate_fence_in(engine),
            Err(EngineFault::InFlightFenceMismatch),
            "a rehashed cursor cannot borrow another flow's state fence"
        );
        assert_eq!(
            MagicEngine::from_serialization_record(engine.pack.clone(), corrupt).err(),
            Some(crate::EngineRestoreError::InFlight(
                EngineFault::InFlightFenceMismatch
            ))
        );
    }
    assert_eq!(engine.serialization_record(), record);
}

#[test]
fn child_spell_decisions_reject_other_games_and_stale_flows_even_when_rehashed() {
    let (engine, _, _, _) = concession::pending_child_spell();
    assert_decision_scope(&engine);
}

#[test]
fn child_opening_decisions_without_an_object_subject_still_have_a_flow_owner() {
    let mut engine = engine([10, 10]);
    let mut command = 1;
    start(&mut engine, &mut command);
    for _ in 0..2 {
        let player = crate::game::mulligan::next_player(&engine).unwrap();
        submit(&mut engine, player, &mut command, MagicCommand::Mulligan);
    }
    assert!(engine.pending_object_group_decision().is_some());
    assert!(matches!(
        engine.in_flight.as_ref().unwrap().subject,
        crate::game::in_flight::InFlightSubject::OpeningHand
    ));
    assert_decision_scope(&engine);
}

fn ready_return() -> (MagicEngine, MagicCommandMeta) {
    let mut engine = engine([3, 7]);
    let parent = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(parent)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .life = 1_i64.into();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let mut command = 1;
    start(&mut engine, &mut command);
    let first = crate::game::mulligan::next_player(&engine).unwrap();
    submit(
        &mut engine,
        first,
        &mut command,
        MagicCommand::KeepOpeningHand,
    );
    let last = crate::game::mulligan::next_player(&engine).unwrap();
    let meta = meta(&engine, last, command);
    (engine, meta)
}

#[test]
fn concession_admission_during_work_does_not_poison_retries_or_cross_a_game_handoff() {
    let (ready, origin) = ready_return();
    let mut expected = ready.clone();
    let completed = expected.submit(origin, MagicCommand::KeepOpeningHand);
    committed(&completed);
    for mode in [
        crate::ExecutionMode::Checked,
        crate::ExecutionMode::Production,
    ] {
        let mut engine = ready.clone();
        engine.set_execution_mode(mode);
        engine.set_work_budget(1).unwrap();
        let mut outcome = engine
            .submit_tracked(origin, MagicCommand::KeepOpeningHand)
            .outcome;
        let request = meta(&engine, PlayerId(2), origin.command_id.0 + 1);
        let mut yields = 0;
        while matches!(outcome, MagicOutcome::WorkYield(_)) {
            yields += 1;
            assert!(yields < 10);
            let before = engine.serialization_record();
            for _ in 0..2 {
                let busy = engine.submit_tracked(request, MagicCommand::Concede);
                assert_eq!(
                    busy.outcome,
                    MagicOutcome::Rejected(crate::CommandRejection::DecisionPending)
                );
                assert!(
                    !busy.replayed,
                    "unadmitted input must be revalidated on retry"
                );
                assert!(
                    engine.serialization_record() == before,
                    "busy input changed checkpoint state"
                );
            }
            engine = MagicEngine::from_serialization_record(engine.pack.clone(), before).unwrap();
            engine.set_execution_mode(mode);
            outcome = engine.resume_work_tracked().unwrap().outcome;
        }
        assert!(yields > 0);
        assert_eq!(outcome, completed);
        assert_eq!(engine.state, expected.state);
        assert_eq!(engine.batches, expected.batches);
        assert_eq!(engine.idempotency, expected.idempotency);
        assert_eq!(engine.state.active_game_id(), engine.state.root_game);
        let before = engine.state.clone();
        let retried = engine.submit_tracked(request, MagicCommand::Concede);
        assert!(!retried.replayed);
        assert_eq!(
            retried.outcome,
            MagicOutcome::Rejected(crate::CommandRejection::StaleRevision)
        );
        assert_eq!(
            engine.state, before,
            "a child request cannot concede its parent"
        );
        assert_eq!(
            engine.submit(origin, MagicCommand::KeepOpeningHand),
            completed
        );
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .unwrap(),
            engine.state
        );
    }
}

fn assert_boundary_scope(engine: &MagicEngine, other: FlowAddress) {
    let record = engine.serialization_record();
    let work = record.boundary_work.as_ref().unwrap();
    let address = work.working_state.active_flow_address();
    assert_eq!(work.frame.address, address);
    assert_eq!(work.frame.validate_for(&work.working_state), Ok(()));
    for wrong in wrong_addresses(address, other) {
        let mut corrupt = record.clone();
        corrupt.boundary_work.as_mut().unwrap().frame.address = wrong;
        assert_eq!(
            MagicEngine::from_serialization_record(engine.pack.clone(), corrupt).err(),
            Some(crate::EngineRestoreError::BoundaryWork(
                EngineFault::InFlightFenceMismatch
            ))
        );
    }
}

#[test]
fn subgame_boundary_frames_follow_the_working_game_without_splitting_the_command() {
    let (ready, meta) = ready_return();
    let child = ready.state.active_flow_address();
    let parent = parent_address(&ready);
    let mut uninterrupted = ready.clone();
    let expected = uninterrupted.submit(meta, MagicCommand::KeepOpeningHand);
    committed(&expected);
    for mode in [
        crate::ExecutionMode::Checked,
        crate::ExecutionMode::Production,
    ] {
        let mut engine = ready.clone();
        engine.set_execution_mode(mode);
        engine.set_work_budget(1).unwrap();
        let mut outcome = engine
            .submit_tracked(meta, MagicCommand::KeepOpeningHand)
            .outcome;
        let mut saw_child = false;
        let mut saw_parent = false;
        let mut previous_events = Vec::new();
        let mut previous_counts = (0, 0);
        for _ in 0..10 {
            if !matches!(outcome, MagicOutcome::WorkYield(_)) {
                break;
            }
            let work = engine.boundary_work.as_ref().unwrap();
            let in_child = work.frame.address == child;
            saw_child |= in_child;
            saw_parent |= !in_child;
            assert_eq!(work.meta, meta);
            assert!(work.events.starts_with(&previous_events));
            assert!(work.completed_iterations >= previous_counts.0);
            assert!(work.completed_slices > previous_counts.1);
            previous_events = work.events.clone();
            previous_counts = (work.completed_iterations, work.completed_slices);
            assert_boundary_scope(&engine, if in_child { parent } else { child });
            assert_eq!(
                engine.state, ready.state,
                "no speculative parent state is published"
            );
            if in_child && work.stage == crate::state::BoundaryStage::SubgameReturn {
                // Seed a child-only value to prove the handoff replaces the whole frame.
                engine.boundary_work.as_mut().unwrap().frame.turn_start =
                    Some(crate::BoundaryTurnStart {
                        player: PlayerId(1),
                        untapped_lands: 113_i64.into(),
                    });
            } else if !in_child {
                assert_eq!(work.frame.address, parent);
                assert!(work.frame.turn_start.is_none());
                assert!(
                    work.working_state.flow_context(child).is_err(),
                    "child runtime is retired"
                );
            }
            let mut restored = MagicEngine::from_serialization_record(
                engine.pack.clone(),
                engine.serialization_record(),
            )
            .expect("restore each transaction frame");
            restored.set_execution_mode(mode);
            let next = engine.resume_work_tracked().unwrap();
            assert_eq!(restored.resume_work_tracked(), Some(next.clone()));
            assert_eq!(
                restored.serialization_record(),
                engine.serialization_record()
            );
            outcome = next.outcome;
        }
        assert!(
            saw_child && saw_parent,
            "exercise both sides of the handoff"
        );
        assert_eq!(outcome, expected);
        assert_eq!(engine.state, uninterrupted.state);
        assert_atomic_commit(&engine, &ready.state, ready.batches.len(), meta, &outcome);
    }
}
