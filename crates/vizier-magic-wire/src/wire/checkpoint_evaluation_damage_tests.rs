use super::*;
use vizier_rules::QueryKind;

pub(super) const SHIELD: &str = "00000000-0000-4000-8000-000000001108";

fn damage_pack() -> CardPack {
    damage_pack_with(|_| {})
}

pub(super) fn damage_pack_with(edit: impl FnOnce(&mut vizier_rules::Program)) -> CardPack {
    let source = format!(
        "{}\n{}",
        include_str!("../../../../fixtures/cards/draw-observation-continuation.jsonl"),
        include_str!("../../../../fixtures/cards/damage-continuation.jsonl"),
    );
    let original = CardPack::from_json_lines(&source).expect("damage and draw fixture");
    damage_pack_from(&original, edit)
}

pub(super) fn damage_pack_from(
    original: &CardPack,
    edit: impl FnOnce(&mut vizier_rules::Program),
) -> CardPack {
    composed_pack(original, 3, |program| {
        let part = Register::new(5, ValueType::Int);
        let amount = Register::new(6, ValueType::Int);
        program.operations.splice(
            0..0,
            [
                Operation::ConstInt {
                    out: part,
                    value: 2,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![program.parameters[0], part],
                },
                Operation::CheckedAdd {
                    out: amount,
                    left: part,
                    right: part,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![program.parameters[0], amount],
                },
            ],
        );
        assert_eq!(program.operations.pop(), Some(Operation::Return));
        let life = Register::new(7, ValueType::Int);
        program.operations.extend([
            Operation::Query {
                out: life,
                kind: QueryKind::PlayerLifeTotal,
                inputs: vec![program.parameters[0]],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![program.parameters[0], life],
            },
            Operation::Return,
        ]);
        program
            .required_capabilities
            .extend([Capability::DamageProposal, Capability::StateQuery]);
        edit(program);
    })
}

fn ready() -> (MagicEngine, u64) {
    ready_with_pack(&damage_pack())
}

pub(super) fn ready_with_pack(pack: &CardPack) -> (MagicEngine, u64) {
    let cards = [DEVICE, LIBRARY, SHIELD].map(|id| pack.id_for_oracle(id).unwrap());
    let (mut engine, mut next) = setup_permanents(pack, 2, &cards);
    let source = object(&engine, cards[2], ZoneKind::Battlefield);
    shields(&mut engine, &mut next, source, 3);
    start_observation(&mut engine, &mut next);
    (engine, next)
}

pub(super) fn shields(engine: &mut MagicEngine, next: &mut u64, source: ObjectId, count: usize) {
    shields_for(engine, next, source, count, PlayerId(1));
}

pub(super) fn shields_for(
    engine: &mut MagicEngine,
    next: &mut u64,
    source: ObjectId,
    count: usize,
    recipient: PlayerId,
) {
    for _ in 0..count {
        if engine.project(PlayerId(1)).priority.holder == Some(PlayerId(2)) {
            commit_test_command(engine, next, PlayerId(2), MagicCommand::PassPriority);
        }
        let meta = player_meta(engine, PlayerId(1), *next);
        let outcome = engine.submit(
            meta,
            MagicCommand::ActivateAbility {
                activation: vizier_magic::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("shield target: {outcome:?}")
        };
        let command = decision
            .choose_single(vizier_magic::Target::Player(recipient))
            .unwrap();
        commit_test_command(engine, next, PlayerId(1), command);
        for player in [PlayerId(1), PlayerId(2)] {
            commit_test_command(engine, next, player, MagicCommand::PassPriority);
        }
    }
}

fn assert_damage_continuation(mode: vizier_magic::ExecutionMode, budget: u32) {
    let (mut engine, next) = ready();
    let mut unsliced = engine.clone();
    engine.set_work_budget(budget).unwrap();
    engine.set_execution_mode(mode);
    let meta = player_meta(&engine, PlayerId(2), next);
    let mut evidence = work::Evidence::default();
    let command = MagicCommand::PassPriority;
    let expected = unsliced.submit(meta, command.clone());
    let actual = engine.submit_tracked(meta, command.clone()).outcome;
    if budget == 2 {
        assert!(matches!(actual, MagicOutcome::WorkYield(_)), "{actual:?}");
    }
    assert_eq!(
        work::restore_slices(&mut engine, actual, meta, &command, &mut evidence, mode),
        expected
    );
    let pack = engine.card_pack().clone();
    for remaining in [3, 2] {
        assert_eq!(engine.state(), unsliced.state());
        assert_eq!(engine.batches(), unsliced.batches());
        assert_eq!(
            engine.state().root_instance().players[&PlayerId(1)]
                .life
                .get(),
            22
        );
        let decision = engine
            .project(PlayerId(1))
            .damage_order
            .expect("computed damage waits for prevention ordering");
        assert_eq!(decision.subject, PlayerId(1));
        assert!(engine.project(PlayerId(2)).damage_order.is_none());
        assert_eq!(decision.options.len(), remaining);
        let bytes = encode_checkpoint_bytes(&engine);
        engine =
            decode_checkpoint_bytes(&bytes, pack.clone()).expect("typed evaluated damage proposal");
        engine.set_execution_mode(mode);
        assert_eq!(encode_checkpoint_bytes(&engine), bytes);
        assert_eq!(
            engine
                .serialization_record()
                .in_flight
                .as_ref()
                .unwrap()
                .meta
                .actor,
            vizier_core::ActorId(102)
        );
        let command = MagicCommand::ChooseDamageInterception {
            decision_id: decision.id,
            decision_revision: decision.revision,
            option: decision.options[0].id,
        };
        let before_rejection = encode_checkpoint_bytes(&engine);
        assert!(matches!(
            engine.submit(player_meta(&engine, PlayerId(2), next), command.clone()),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(encode_checkpoint_bytes(&engine), before_rejection);
        let meta = player_meta(&engine, decision.subject, next);
        let expected = unsliced.submit(meta, command.clone());
        let actual = engine.submit_tracked(meta, command.clone()).outcome;
        let actual = work::restore_slices(&mut engine, actual, meta, &command, &mut evidence, mode);
        assert_eq!(actual, expected);
        let complete = encode_checkpoint_bytes(&engine);
        let retry = engine.submit_tracked(meta, command);
        assert!(retry.replayed);
        assert_eq!(retry.outcome, expected);
        assert_eq!(encode_checkpoint_bytes(&engine), complete);
    }
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        21
    );
    // The shields are spent; what remains records the damage for the turn.
    assert!(
        engine.state().effects().iter().all(|(_, effect)| matches!(
            effect.kind,
            vizier_magic::state::EffectKind::Scheduled(_)
        ))
    );
    let decision = engine
        .pending_discard_placement_decision()
        .expect("following draw still offers its discard choice");
    let command = decision.choose(decision.cards.clone()).unwrap();
    let meta = player_meta(&engine, decision.player, next);
    let expected = unsliced.submit(meta, command.clone());
    let actual = engine.submit_tracked(meta, command.clone()).outcome;
    if budget == 2 {
        assert!(matches!(actual, MagicOutcome::WorkYield(_)), "{actual:?}");
    }
    assert_eq!(
        work::restore_slices(&mut engine, actual, meta, &command, &mut evidence, mode),
        expected
    );
    assert_eq!(engine.state(), unsliced.state());
    assert_eq!(engine.batches(), unsliced.batches());
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        48
    );
    decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack)
        .expect("completed damage/draw replay");
}

#[test]
fn evaluated_damage_choices_resume_computed_work_and_following_draws() {
    assert_damage_continuation(vizier_magic::ExecutionMode::Production, 1_000);
}

#[test]
fn checked_evaluated_damage_choices_survive_work_slices() {
    assert_damage_continuation(vizier_magic::ExecutionMode::Checked, 2);
}

/// A paused damage choice always records prevention progress; restore must not
/// accept the request without it even when the resume fence is refreshed.
#[test]
fn damage_choice_restore_requires_prevention_progress() {
    let (mut engine, next) = ready();
    let outcome = engine.submit(
        player_meta(&engine, PlayerId(2), next),
        MagicCommand::PassPriority,
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedDamageOrder(_)),
        "{outcome:?}"
    );
    let pack = engine.card_pack().clone();
    MagicEngine::from_serialization_record(pack.clone(), engine.serialization_record())
        .expect("a damage choice with progress restores");

    let mut record = engine.serialization_record();
    let in_flight = record.in_flight.as_mut().expect("damage choice");
    let Some(crate::state::EvaluationRequest::Damage(request)) = in_flight
        .evaluation
        .as_mut()
        .and_then(|evaluation| evaluation.requests.front_mut())
    else {
        panic!("pending evaluated damage request");
    };
    assert!(request.progress.take().is_some());
    in_flight.refresh_hash();
    assert!(matches!(
        MagicEngine::from_serialization_record(pack, record),
        Err(vizier_magic::EngineRestoreError::InFlight(
            vizier_magic::EngineFault::InvalidInFlightCursor
        ))
    ));
}

#[test]
fn damage_choice_checkpoints_require_the_retained_evaluator() {
    let (mut engine, next) = ready();
    let outcome = engine.submit(
        player_meta(&engine, PlayerId(2), next),
        MagicCommand::PassPriority,
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedDamageOrder(_)),
        "{outcome:?}"
    );
    assert!(engine.project(PlayerId(1)).damage_order.is_some());
    let pack = engine.card_pack().clone();
    let checkpoint =
        private::PrivateCheckpoint::decode(encode_checkpoint_bytes(&engine).as_slice()).unwrap();
    for field in 0..4 {
        let mut corrupt = checkpoint.clone();
        let cursor = corrupt.in_flight.as_mut().unwrap();
        match field {
            0 => cursor.evaluation = None,
            1 => cursor.evaluation.as_mut().unwrap().program = u32::MAX,
            2 => cursor.evaluation.as_mut().unwrap().continuation = None,
            3 => {
                cursor
                    .evaluation
                    .as_mut()
                    .unwrap()
                    .continuation
                    .as_mut()
                    .unwrap()
                    .remaining_work = u64::MAX;
            }
            _ => unreachable!(),
        }
        assert!(
            decode_checkpoint_bytes(&corrupt.encode_to_vec(), pack.clone()).is_err(),
            "corrupt damage evaluation {field}"
        );
    }
}
