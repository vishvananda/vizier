use super::*;
use vizier_magic::state::{BoundaryStage, EvaluationGroup};
use vizier_rules::{IterationAuthority, QueryKind, RegionKind, SelectorKind};

/// Audit command-created setup once, then restore the changing suffix from its
/// exact state snapshot. Final replay still includes the complete setup history.
pub(super) struct SetupSnapshot {
    initial: vizier_magic::state::MagicState,
    batches: Vec<vizier_magic::state::CommittedBatch>,
}

impl SetupSnapshot {
    pub(super) fn take(engine: &mut MagicEngine) -> Self {
        let pack = engine.card_pack().clone();
        let bytes = encode_checkpoint_bytes(engine);
        let audited = decode_checkpoint_bytes(&bytes, pack.clone()).expect("audit full setup");
        assert_eq!(encode_checkpoint_bytes(&audited), bytes);
        let mut record = audited.serialization_record();
        assert!(record.in_flight.is_none() && record.boundary_work.is_none());
        let initial = std::mem::replace(&mut record.initial_state, record.state.clone());
        let batches = std::mem::take(&mut record.batches);
        record.idempotency.clear();
        let state = record.state.clone();
        *engine =
            MagicEngine::from_serialization_record(pack, record).expect("verified setup snapshot");
        engine.set_execution_mode(vizier_magic::ExecutionMode::Production);
        assert_eq!(engine.state(), &state);
        Self { initial, batches }
    }

    pub(super) fn assert_complete_replay(mut self, engine: &MagicEngine) {
        self.batches.extend_from_slice(engine.batches());
        assert_eq!(
            MagicEngine::production_replay(self.initial, &self.batches).unwrap(),
            *engine.state()
        );
    }
}

fn grouped_pack() -> CardPack {
    let original = CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/draw-observation-continuation.jsonl"
    ))
    .expect("draw-observation fixture");
    composed_pack(&original, 3, |program| {
        let objects = Register::new(6, ValueType::ObjectSet);
        let object = Register::new(7, ValueType::Object);
        let count = Register::new(8, ValueType::Int);
        let source = Register::new(10, ValueType::Region);
        let destination = Register::new(11, ValueType::Region);
        let target = Register::new(12, ValueType::Target);
        program.operations.splice(
            0..0,
            [
                Operation::ResolveRegion {
                    out: source,
                    kind: RegionKind::Library,
                    owner: Some(program.parameters[0]),
                },
                Operation::ResolveRegion {
                    out: destination,
                    kind: RegionKind::Graveyard,
                    owner: Some(program.parameters[0]),
                },
                Operation::ConstInt {
                    out: count,
                    value: 2,
                },
                Operation::Select {
                    out: objects,
                    selector: SelectorKind::TopObjectsInRegion,
                    inputs: vec![source, count],
                    maximum: 2,
                },
                Operation::Simultaneous {
                    maximum: 2,
                    operations: vec![Operation::ForEach {
                        collection: objects,
                        item: object,
                        maximum: 2,
                        authority: IterationAuthority::FiniteCollection,
                        operations: vec![
                            Operation::AsTarget {
                                out: target,
                                input: object,
                            },
                            Operation::ProposeEvent {
                                kind: ProposalKind::ZoneMove,
                                inputs: vec![target, destination, program.parameters[0]],
                            },
                        ],
                    }],
                },
            ],
        );
        assert_eq!(program.operations.pop(), Some(Operation::Return));
        let life = Register::new(9, ValueType::Int);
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
        program.required_capabilities.extend([
            Capability::CandidateSelection,
            Capability::ZoneMoveProposal,
            Capability::RegionQuery,
            Capability::StateQuery,
        ]);
    })
}

#[derive(Default)]
pub(super) struct Evidence {
    slices: u64,
    carried_credit: bool,
    partial_group: bool,
    owner: Option<vizier_core::ActorId>,
}

impl Evidence {
    pub(super) const fn restored_slices(&self) -> u64 {
        self.slices
    }

    pub(super) fn assert_partial_group_restored(&self) {
        assert!(self.slices > 0 && self.partial_group);
    }

    pub(super) fn for_actor(owner: vizier_core::ActorId) -> Self {
        Self {
            owner: Some(owner),
            ..Self::default()
        }
    }
}

pub(super) fn restore_slices(
    engine: &mut MagicEngine,
    mut outcome: MagicOutcome,
    meta: vizier_magic::MagicCommandMeta,
    command: &MagicCommand,
    evidence: &mut Evidence,
    mode: vizier_magic::ExecutionMode,
) -> MagicOutcome {
    let safe_state = engine.state().clone();
    let safe_batches = engine.batches().to_vec();
    let pack = engine.card_pack().clone();
    while let MagicOutcome::WorkYield(pending) = outcome {
        let record = engine.serialization_record();
        let work = record.boundary_work.as_ref().unwrap();
        if let Some(retained) = &work.evaluation {
            // The verified program supplies a deterministic bound, not a timeout.
            assert!(pending.completed_slices <= retained.initial_remaining_work + 1);
            evidence.carried_credit |= retained.credit >= u64::from(work.work_budget);
            evidence.partial_group |= retained.evaluation.continuation.cursor.frames.iter().any(|frame| {
                matches!(&frame.group, Some(EvaluationGroup::Simultaneous { effects, .. }) if !effects.is_empty())
            });
        }
        assert_eq!(engine.state(), &safe_state, "work must not commit a prefix");
        assert_eq!(engine.batches(), safe_batches);
        assert_eq!(
            work.meta.actor,
            evidence.owner.unwrap_or(vizier_core::ActorId(102))
        );
        assert_eq!(work.meta.command_id, meta.command_id);
        let bytes = encode_checkpoint_bytes(engine);
        *engine = decode_checkpoint_bytes(&bytes, pack.clone()).unwrap_or_else(|error| {
            panic!(
                "restore private evaluated work: {error:?}; native={:?}; evaluation={:?}",
                MagicEngine::from_serialization_record(pack.clone(), engine.serialization_record())
                    .map(|_| ()),
                work.evaluation
            )
        });
        engine.set_execution_mode(mode);
        assert_eq!(encode_checkpoint_bytes(engine), bytes);
        let retry = engine.submit_tracked(meta, command.clone());
        assert!(retry.replayed);
        assert_eq!(retry.outcome, outcome);
        assert_eq!(encode_checkpoint_bytes(engine), bytes);
        outcome = engine.resume_work_tracked().expect("pending work").outcome;
        evidence.slices += 1;
    }
    outcome
}

#[test]
fn live_grouped_evaluation_restores_each_slice_and_reduces_before_later_queries() {
    assert_live_grouped_evaluation(vizier_magic::ExecutionMode::Production);
}

#[test]
fn checked_grouped_evaluation_restores_each_slice_and_reduces_before_later_queries() {
    assert_live_grouped_evaluation(vizier_magic::ExecutionMode::Checked);
}

fn assert_live_grouped_evaluation(mode: vizier_magic::ExecutionMode) {
    let pack = grouped_pack();
    let (initial, next) = ready_with_pack(&pack, 4);
    let mut unsliced = initial.clone();
    let meta = player_meta(&initial, PlayerId(2), next);
    let command = MagicCommand::PassPriority;
    let expected = unsliced.submit(meta, command.clone());
    assert!(
        matches!(expected, MagicOutcome::Committed(_)),
        "{expected:?}"
    );
    let mut engine = initial.clone();
    engine.set_execution_mode(mode);
    engine.set_work_budget(2).unwrap();
    let outcome = engine.submit_tracked(meta, command.clone()).outcome;
    let work = engine.serialization_record().boundary_work.unwrap();
    assert_eq!(work.stage, BoundaryStage::Evaluation);
    assert!(work.events.is_empty());
    assert!(work.parent.is_none());
    let mut evidence = Evidence::default();
    let actual = restore_slices(&mut engine, outcome, meta, &command, &mut evidence, mode);
    assert_eq!(actual, expected);
    assert!(evidence.carried_credit);
    assert!(evidence.partial_group);
    assert_eq!(engine.state(), unsliced.state());
    assert_eq!(engine.batches(), unsliced.batches());
    let decision = engine
        .pending_discard_placement_decision()
        .expect("observed draw after the group");
    let command = decision.choose(decision.cards.clone()).unwrap();
    let meta = player_meta(&engine, decision.player, next);
    let mut expected_engine = unsliced.clone();
    let expected = expected_engine.submit(meta, command.clone());
    let outcome = engine.submit_tracked(meta, command.clone()).outcome;
    assert!(matches!(outcome, MagicOutcome::WorkYield(_)), "{outcome:?}");
    assert_eq!(
        restore_slices(&mut engine, outcome, meta, &command, &mut evidence, mode),
        expected
    );
    assert_eq!(engine.state(), expected_engine.state());
    assert_eq!(engine.batches(), expected_engine.batches());
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        46
    );
    decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack.clone())
        .expect("finished replay");
}

#[test]
fn evaluated_work_rejects_corrupt_credit_program_position_and_owner() {
    let pack = grouped_pack();
    let (mut engine, next) = ready_with_pack(&pack, 4);
    engine.set_work_budget(1).unwrap();
    let outcome = engine
        .submit_tracked(
            player_meta(&engine, PlayerId(2), next),
            MagicCommand::PassPriority,
        )
        .outcome;
    assert!(matches!(outcome, MagicOutcome::WorkYield(_)), "{outcome:?}");
    let initial = engine.serialization_record().boundary_work.unwrap();
    assert_eq!(initial.completed_iterations, 0);
    assert_eq!(initial.evaluation.as_ref().unwrap().credit, 1);
    assert!(initial.events.is_empty());
    for field in 0..10 {
        let mut record = engine.serialization_record();
        let work = record.boundary_work.as_mut().unwrap();
        let retained = work.evaluation.as_mut().unwrap();
        match field {
            0 => retained.credit += 1,
            1 => {
                retained.evaluation.program = vizier_content_magic::ProgramId::from_index(u32::MAX);
            }
            2 => retained.evaluation.continuation.cursor.root_next = u32::MAX,
            3 => retained.evaluation.continuation.state.remaining_work = u64::MAX,
            4 => retained.evaluation.continuation.failed = true,
            5 => retained.object = vizier_core::ObjectId::from_parts(u32::MAX, 1),
            6 => retained.initial_remaining_work = u64::MAX,
            7 => work.parent = Some(vizier_core::EventSeq(1)),
            8 => work.frame.priority_holder = Some(PlayerId(1)),
            // Requests pause only inside a decision; work slices never carry one.
            9 => retained
                .evaluation
                .requests
                .push_back(crate::state::EvaluationRequest::Damage(
                    crate::state::DamageInstruction {
                        targets: vec![(crate::state::TargetRef::Player(PlayerId(1)), 1)],
                        result: None,
                        progress: None,
                    },
                )),
            _ => unreachable!(),
        }
        retained.resume_hash = retained.calculate_hash();
        assert!(
            MagicEngine::from_serialization_record(pack.clone(), record).is_err(),
            "corrupt work field {field}"
        );
    }
    let bytes = encode_checkpoint_bytes(&engine);
    let checkpoint = private::PrivateCheckpoint::decode(bytes.as_slice()).unwrap();
    assert_pending_flow_scope(&checkpoint, &pack);
    let mut missing = checkpoint.clone();
    missing.boundary_work.as_mut().unwrap().evaluation = None;
    assert!(decode_checkpoint_bytes(&missing.encode_to_vec(), pack.clone()).is_err());
    let mut corrupt = checkpoint;
    corrupt
        .boundary_work
        .as_mut()
        .unwrap()
        .evaluation
        .as_mut()
        .unwrap()
        .resume_hash
        .as_mut()
        .unwrap()
        .value[0] ^= 1;
    assert!(decode_checkpoint_bytes(&corrupt.encode_to_vec(), pack).is_err());
}
