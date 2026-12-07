use super::*;

const SANCTUARY: &str = "00000000-0000-4000-8000-000000001107";

fn setup() -> (MagicEngine, Driver) {
    let source = format!(
        "{}\n{}",
        cards(),
        include_str!("../../../../fixtures/cards/draw-replacement-continuation.jsonl")
    );
    let pack = composed_pack_from(
        &CardPack::from_json_lines(&source).unwrap(),
        true,
        |program| {
            let count = Register::new(6, ValueType::Int);
            program.operations.splice(
                0..0,
                [
                    Operation::ConstInt {
                        out: count,
                        value: 2,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        inputs: vec![program.parameters[0], count],
                    },
                ],
            );
            program
                .required_capabilities
                .insert(Capability::DrawProposal);
        },
    );
    let (mut engine, _, mut driver, _, second) = setup_battlefield_with_pack(
        MatchId(*b"draw-skip-counts"),
        pack,
        &[],
        &[SINDBAD, SANCTUARY, BEARS, BEARS],
    );
    for (index, object) in second[2..].iter().copied().enumerate() {
        move_to_zone(
            &mut engine,
            object,
            ZoneKind::Library,
            Some(PlayerId(2)),
            ObjectRole::ZoneCard,
            985 + u64::try_from(index).unwrap(),
        );
    }
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    pass_first(&mut engine, &mut driver);
    let outcome = pass_last(&mut engine, &mut driver);
    let MagicOutcome::SuspendedReplacement(choice) = outcome else {
        panic!("mandatory draw: {outcome:?}")
    };
    driver.commit(&mut engine, PlayerId(2), choice.choose(1).unwrap());
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Draw));
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: second[0],
                ability_ordinal: 0,
            },
        },
    );
    pass_first(&mut engine, &mut driver);
    let outcome = pass_last(&mut engine, &mut driver);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    (engine, driver)
}

fn pass_first(engine: &mut MagicEngine, driver: &mut Driver) {
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("priority")
    };
    driver.commit(engine, holder, MagicCommand::PassPriority);
}

fn pass_last(engine: &mut MagicEngine, driver: &mut Driver) -> MagicOutcome {
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("priority")
    };
    driver.submit(
        engine,
        holder,
        MagicCommand::PassPriority,
        "resolve draw".to_owned(),
    )
}

#[test]
fn evaluated_draw_counts_preserve_each_skip_choice_and_following_instruction() {
    assert_skip_chain([1, 0, 1], 1);
}

#[test]
fn evaluated_draws_clear_answers_after_a_zero_event_request() {
    assert_skip_chain([1, 1, 1], 0);
}

#[test]
fn work_slices_preserve_distinct_event_free_draw_decisions() {
    let (mut engine, driver) = setup();
    let mut uninterrupted = engine.clone();
    engine.set_work_budget(1).unwrap();
    let mut event_free_yield = false;
    for _ in 0..3 {
        let choice = engine.pending_replacement_decision().unwrap();
        let command = choice.choose(1).unwrap();
        let meta = driver.meta(&engine, PlayerId(2));
        let expected = uninterrupted.submit(meta, command.clone());
        let state = engine.state.clone();
        let mut outcome = engine.submit_tracked(meta, command.clone()).outcome;
        while matches!(outcome, MagicOutcome::WorkYield(_)) {
            assert_eq!(engine.state, state, "work cannot expose a partial command");
            let record = engine.serialization_record();
            let work = record.boundary_work.as_ref().unwrap();
            event_free_yield |= work.events.is_empty();
            if let Some(retained) = &work.evaluation {
                assert!(work.completed_slices <= retained.initial_remaining_work + 1);
                assert_eq!(
                    retained.last_decision_revision,
                    Some(choice.expected_revision)
                );
            }
            engine = MagicEngine::from_serialization_record(engine.pack.clone(), record.clone())
                .expect("restore work between event-free decisions");
            let retry = engine.submit_tracked(meta, command.clone());
            assert!(retry.replayed);
            assert_eq!(retry.outcome, outcome);
            assert_eq!(engine.serialization_record(), record);
            outcome = engine.resume_work_tracked().unwrap().outcome;
        }
        assert_eq!(outcome, expected);
        assert_eq!(engine.state, uninterrupted.state);
        assert_eq!(engine.batches(), uninterrupted.batches());
        if let Some(next) = engine.pending_replacement_decision() {
            assert!(next.expected_revision > choice.expected_revision);
        }
        let record = engine.serialization_record();
        assert!(engine.submit_tracked(meta, command).replayed);
        assert_eq!(engine.serialization_record(), record);
    }
    assert!(event_free_yield);
    assert!(engine.in_flight.is_none());
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 23);
}

fn assert_skip_chain(options: [u32; 3], draws: usize) {
    let (mut engine, driver) = setup();
    engine.set_execution_mode(crate::ExecutionMode::Checked);
    let before = engine.state.clone();
    let batches = engine.batches().len();
    for (index, option) in options.into_iter().enumerate() {
        let choice = engine
            .pending_replacement_decision()
            .expect("independent draw choice");
        assert_eq!(choice.player, PlayerId(2));
        assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 20);
        let mut restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .expect("restore pending draw operands");
        restored.set_execution_mode(crate::ExecutionMode::Production);
        let command = choice.choose(option).unwrap();
        let meta = driver.meta(&engine, PlayerId(2));
        let outcome = engine.submit(meta, command.clone());
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedReplacement(_)
            ),
            "{outcome:?}"
        );
        assert_eq!(restored.submit(meta, command.clone()), outcome);
        let record = engine.serialization_record();
        assert_eq!(restored.serialization_record(), record);
        assert_eq!(engine.submit(meta, command), outcome);
        assert_eq!(engine.serialization_record(), record);
        if index == 0 {
            assert_eq!(
                engine.state, before,
                "first of two choices cannot commit a partial draw"
            );
            assert_eq!(engine.batches().len(), batches);
        }
    }
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 23);
    assert!(engine.in_flight.is_none());
    let events = engine.batches()[batches..]
        .iter()
        .flat_map(|batch| &batch.events)
        .collect::<Vec<_>>();
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event.kind, MagicEventKind::CardsDrawn { .. }))
            .count(),
        draws
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event.kind, MagicEventKind::ObjectKnowledgeGranted { .. })),
        "a skipped observed draw reveals nothing"
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn pending_evaluated_draws_validate_the_request_and_choice_together() {
    let (engine, _) = setup();
    for field in 0..5 {
        let mut record = engine.serialization_record();
        let cursor = record.in_flight.as_mut().unwrap();
        let evaluation = cursor.evaluation.as_mut().unwrap();
        let Some(crate::state::EvaluationRequest::Draw(draw)) = evaluation.requests.front_mut()
        else {
            panic!("pending evaluated draw")
        };
        match field {
            0 => evaluation.requests.clear(),
            1 => draw.count = 0,
            2 => draw.player = PlayerId(1),
            3 => draw.player = PlayerId(u32::MAX),
            4 => {
                draw.observation = Some(
                    crate::state::DrawObservation::RevealAndDiscardUnlessCardTypes {
                        allowed_type_mask: 1,
                        discard_nonmatching: true,
                    },
                );
            }
            _ => unreachable!(),
        }
        cursor.refresh_hash();
        assert!(
            MagicEngine::from_serialization_record(engine.pack.clone(), record).is_err(),
            "corrupt pending draw {field}"
        );
    }
}
