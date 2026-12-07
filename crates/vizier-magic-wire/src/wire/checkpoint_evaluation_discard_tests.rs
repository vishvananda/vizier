use super::*;
use vizier_magic::InFlightStage;
use vizier_rules::{ActionKind, IterationAuthority, QueryKind, SelectorKind};

pub(super) fn discard_pack(looped: bool) -> CardPack {
    let original = CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/draw-observation-continuation.jsonl"
    ))
    .unwrap();
    composed_pack(&original, 3, |program| {
        let tail = program.operations.split_off(program.operations.len() - 3);
        let player = program.parameters[0];
        let one = Register::new(5, ValueType::Int);
        let draw = Register::new(6, ValueType::Int);
        let discard = Register::new(7, ValueType::Int);
        program
            .required_capabilities
            .remove(&Capability::CoreAction(
                ActionKind::DrawRevealDiscardUnlessCardTypes,
            ));
        program
            .required_capabilities
            .extend([Capability::CandidateSelection, Capability::PlayerDecision]);
        if looped {
            program
                .required_capabilities
                .remove(&Capability::DrawProposal);
            let players = Register::new(8, ValueType::PlayerSet);
            let item = Register::new(9, ValueType::Player);
            program.operations = vec![
                Operation::Select {
                    out: players,
                    selector: SelectorKind::PlayersInTurnOrder,
                    inputs: Vec::new(),
                    maximum: 2,
                },
                Operation::ForEach {
                    collection: players,
                    item,
                    maximum: 2,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![Operation::ApplyAction {
                        kind: ActionKind::DiscardChosen,
                        inputs: vec![item, item],
                        continuation_slot: Some(0),
                        item_bound: 4,
                    }],
                },
            ];
            program
                .required_capabilities
                .insert(Capability::CoreAction(ActionKind::DiscardChosen));
        } else {
            program.operations = vec![
                Operation::ConstInt { out: one, value: 1 },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![player, one],
                },
                Operation::CheckedAdd {
                    out: draw,
                    left: one,
                    right: one,
                },
                Operation::CheckedAdd {
                    out: discard,
                    left: draw,
                    right: one,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![player, draw],
                },
                Operation::ConstBool {
                    out: Register::new(8, ValueType::Bool),
                    value: false,
                },
                Operation::ApplyAction {
                    kind: ActionKind::DrawThenDiscardChosen,
                    inputs: vec![player, draw, discard, Register::new(8, ValueType::Bool)],
                    continuation_slot: Some(0),
                    item_bound: 4,
                },
            ];
            program.required_capabilities.extend([
                Capability::DrawProposal,
                Capability::CoreAction(ActionKind::DrawThenDiscardChosen),
            ]);
        }
        program.operations.extend(tail);
        if !looped {
            assert_eq!(program.operations.pop(), Some(Operation::Return));
            let life = Register::new(10, ValueType::Int);
            program.operations.extend([
                Operation::Query {
                    out: life,
                    kind: QueryKind::PlayerLifeTotal,
                    inputs: vec![player],
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![player, life],
                },
                Operation::Return,
            ]);
            program.required_capabilities.insert(Capability::StateQuery);
        }
    })
}

fn choose_first(engine: &MagicEngine, player: PlayerId, remaining: usize) -> MagicCommand {
    let projected = engine
        .project(player)
        .object_choice
        .expect("private discard choice");
    assert_eq!(projected.subject, player);
    let record = engine.serialization_record();
    let cursor = record.in_flight.unwrap();
    assert_eq!(cursor.meta.actor, vizier_core::ActorId(102));
    let InFlightStage::ObjectChoice { candidates, .. } = cursor.stage else {
        panic!("discard stage")
    };
    assert_eq!(candidates.len(), remaining);
    MagicCommand::ChooseObject {
        decision_id: projected.id,
        decision_revision: projected.revision,
        object: candidates[0],
    }
}

fn assert_computed_discard(mode: vizier_magic::ExecutionMode, budget: u32) {
    let pack = discard_pack(false);
    let (mut engine, next) = ready_with_pack(&pack, 4);
    let mut reference = engine.clone();
    engine.set_execution_mode(mode);
    engine.set_work_budget(budget).unwrap();
    let meta = player_meta(&engine, PlayerId(2), next);
    let command = MagicCommand::PassPriority;
    let expected = reference.submit(meta, command.clone());
    let actual = engine.submit_tracked(meta, command.clone()).outcome;
    if budget == 2 {
        assert!(matches!(actual, MagicOutcome::WorkYield(_)));
    }
    let mut evidence = work::Evidence::default();
    assert_eq!(
        work::restore_slices(&mut engine, actual, meta, &command, &mut evidence, mode),
        expected
    );
    for remaining in [3, 2, 1] {
        assert_eq!(engine.state(), reference.state());
        assert_eq!(engine.batches(), reference.batches());
        assert_eq!(
            engine.state().root_instance().players[&PlayerId(1)]
                .life
                .get(),
            22
        );
        let bytes = encode_checkpoint_bytes(&engine);
        engine = decode_checkpoint_bytes(&bytes, pack.clone()).expect("retained computed discard");
        engine.set_execution_mode(mode);
        assert_eq!(encode_checkpoint_bytes(&engine), bytes);
        assert!(engine.project(PlayerId(2)).object_choice.is_none());
        let command = choose_first(&engine, PlayerId(1), remaining);
        let meta = player_meta(&engine, PlayerId(1), next);
        let expected = reference.submit(meta, command.clone());
        let actual = engine.submit_tracked(meta, command.clone()).outcome;
        assert_eq!(
            work::restore_slices(&mut engine, actual, meta, &command, &mut evidence, mode),
            expected
        );
        let bytes = encode_checkpoint_bytes(&engine);
        let retry = engine.submit_tracked(meta, command);
        assert!(retry.replayed);
        assert_eq!(retry.outcome, expected);
        assert_eq!(encode_checkpoint_bytes(&engine), bytes);
    }
    let decision = engine
        .pending_discard_placement_decision()
        .expect("Leng replaces the full chosen batch");
    assert_eq!(decision.cards.len(), 3);
    let bytes = encode_checkpoint_bytes(&engine);
    engine = decode_checkpoint_bytes(&bytes, pack.clone()).unwrap();
    engine.set_execution_mode(mode);
    let command = decision.choose(decision.cards[..2].to_vec()).unwrap();
    let meta = player_meta(&engine, PlayerId(1), next);
    let expected = reference.submit(meta, command.clone());
    let actual = engine.submit_tracked(meta, command.clone()).outcome;
    assert_eq!(
        work::restore_slices(&mut engine, actual, meta, &command, &mut evidence, mode),
        expected
    );
    assert_eq!(engine.state(), reference.state());
    assert_eq!(engine.batches(), reference.batches());
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        50
    );
    decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack)
        .expect("completed discard replay");
}

#[test]
fn computed_counts_continue_after_chosen_discard_and_placement() {
    assert_computed_discard(vizier_magic::ExecutionMode::Production, 1_000);
}

#[test]
fn checked_computed_discard_preserves_each_work_slice_and_answer() {
    assert_computed_discard(vizier_magic::ExecutionMode::Checked, 2);
}

#[test]
fn chosen_discard_retains_loop_recipients_and_skips_empty_hands() {
    let pack = discard_pack(true);
    let (mut engine, next) = ready_with_pack(&pack, 1);
    let outcome = engine.submit(
        player_meta(&engine, PlayerId(2), next),
        MagicCommand::PassPriority,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.project(PlayerId(1)).object_choice.is_none());
    let command = choose_first(&engine, PlayerId(2), 2);
    engine = decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack.clone()).unwrap();
    let outcome = engine.submit(player_meta(&engine, PlayerId(2), next), command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        23
    );
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(2)]
            .life
            .get(),
        20
    );
    decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack)
        .expect("looped discard replay");
}

#[test]
fn chosen_discard_rejects_a_cursor_owned_by_the_discarding_player_instead_of_the_chooser() {
    let pack = discard_pack(true);
    let (mut engine, next) = ready_with_pack(&pack, 1);
    let outcome = engine.submit(
        player_meta(&engine, PlayerId(2), next),
        MagicCommand::PassPriority,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");

    let mut record = engine.serialization_record();
    let cursor = record.in_flight.as_mut().expect("chosen discard cursor");
    assert_eq!(cursor.decision_player, PlayerId(2));
    let request = cursor
        .evaluation
        .as_mut()
        .and_then(|evaluation| evaluation.requests.front_mut())
        .expect("discard request");
    let vizier_magic::state::EvaluationRequest::Discard(request) = request else {
        panic!("discard request")
    };
    assert_eq!(request.player, PlayerId(2));
    request.chooser = PlayerId(1);

    assert!(
        MagicEngine::from_serialization_record(pack, record).is_err(),
        "the restored cursor must belong to the chooser"
    );
}

#[test]
fn queued_discard_survives_a_pre_draw_replacement_choice() {
    let (mut engine, pack, next) = draw_replacements::setup_with_program(
        vizier_magic::ExecutionMode::Checked,
        false,
        |program| {
            let only_drawn = Register::new(6, ValueType::Bool);
            let operation_index = program
                .operations
                .iter()
                .position(|operation| {
                    matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::DrawRevealDiscardUnlessCardTypes,
                            ..
                        }
                    )
                })
                .unwrap();
            program.operations.insert(
                operation_index,
                Operation::ConstBool {
                    out: only_drawn,
                    value: false,
                },
            );
            for operation in &mut program.operations {
                if let Operation::ApplyAction {
                    kind,
                    inputs,
                    item_bound,
                    continuation_slot,
                } = operation
                    && *kind == ActionKind::DrawRevealDiscardUnlessCardTypes
                {
                    *kind = ActionKind::DrawThenDiscardChosen;
                    *inputs = vec![
                        program.parameters[0],
                        Register::new(5, ValueType::Int),
                        Register::new(5, ValueType::Int),
                        only_drawn,
                    ];
                    *item_bound = 4;
                    *continuation_slot = Some(0);
                }
            }
            program
                .required_capabilities
                .remove(&Capability::CoreAction(
                    ActionKind::DrawRevealDiscardUnlessCardTypes,
                ));
            program.required_capabilities.extend([
                Capability::CoreAction(ActionKind::DrawThenDiscardChosen),
                Capability::CandidateSelection,
                Capability::PlayerDecision,
            ]);
        },
    );
    let cursor = engine.serialization_record().in_flight.unwrap();
    let requests = cursor.evaluation.unwrap().requests;
    assert!(matches!(
        requests.front(),
        Some(vizier_magic::state::EvaluationRequest::Draw(_))
    ));
    assert!(matches!(
        requests.back(),
        Some(vizier_magic::state::EvaluationRequest::Discard(_))
    ));
    assert_eq!(requests.len(), 2);
    let decision = engine.pending_object_group_decision().unwrap();
    draw_replacements::restored_answer(
        &mut engine,
        &pack,
        next,
        decision.choose(vec![decision.candidates[1]]).unwrap(),
    );
    let command = choose_first(&engine, PlayerId(1), 1);
    draw_replacements::restored_answer(&mut engine, &pack, next, command);
    let decision = engine.pending_discard_placement_decision().unwrap();
    let outcome = draw_replacements::restored_answer(
        &mut engine,
        &pack,
        next,
        decision.choose(decision.cards.clone()).unwrap(),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        24
    );
}
