use crate::state::{EvaluatedProposal, EvaluatedZoneMove};
use vizier_core::ObjectId;
use vizier_rules::{ProposalKind, work_price};

use super::*;
use crate::game::evaluator::sequence::Stop;
use crate::state::{ObjectLocation, RegionId, TargetRef};

pub(super) fn sliced(
    cursor: &mut Continuation,
    program: &Program,
    ruleset: &Ruleset,
    minimum: u64,
) -> Vec<ProgramEffect> {
    let verification = ruleset.verify(program).unwrap();
    let mut budget = minimum;
    let mut effects = Vec::new();
    for _ in 0..128 {
        let before = cursor.remaining_work();
        let chunk = cursor
            .resume(&NoQueries, ruleset, program, Mode::Slice { work: budget })
            .unwrap();
        cursor.validate_for_program(program, verification).unwrap();
        assert!(before - cursor.remaining_work() <= budget);
        assert!(!chunk.fizzled);
        effects.extend(chunk.effects);
        match chunk.stop {
            Stop::Complete => {
                assert!(chunk.complete);
                return effects;
            }
            Stop::Work { required } => {
                assert!(!chunk.complete);
                budget = minimum.max(required);
            }
            Stop::Effect => panic!("work slices stop on work or completion"),
        }
    }
    panic!("bounded program did not finish within 128 slices");
}

#[test]
fn work_slices_preserve_effects_registers_and_exact_charges() {
    let (program, ruleset) = program();
    for branch in [false, true] {
        let mut expected = continuation(&program, &ruleset, branch);
        let effects = expected
            .resume(&NoQueries, &ruleset, &program, Mode::Drain)
            .unwrap()
            .effects;
        for budget in [0, 1, 2, 3, 7, 19, 1_000] {
            let mut cursor = continuation(&program, &ruleset, branch);
            assert_eq!(sliced(&mut cursor, &program, &ruleset, budget), effects);
            assert_eq!(
                cursor, expected,
                "same complete typed state at budget {budget}"
            );
        }
    }
}

#[test]
fn insufficient_slice_does_not_consume_the_next_instruction() {
    let (program, ruleset) = program();
    let mut cursor = continuation(&program, &ruleset, true);
    let before = cursor.clone();
    for _ in 0..2 {
        let chunk = cursor
            .resume(&NoQueries, &ruleset, &program, Mode::Slice { work: 0 })
            .unwrap();
        assert_eq!(
            chunk.stop,
            Stop::Work {
                required: work_price::ITERATION
            }
        );
        assert!(chunk.effects.is_empty() && !chunk.complete);
        assert_eq!(cursor, before);
    }
    assert_eq!(
        cursor
            .resume(&NoQueries, &ruleset, &program, Mode::UntilEffect)
            .unwrap()
            .effects,
        vec![ProgramEffect::DrawRevealDiscardUnlessCardTypes {
            player: PlayerId(1),
            allowed_type_mask: PermanentType::Land.runtime_bit(),
        }]
    );
}

fn grouped(deferred: bool) -> (Program, Ruleset, Vec<RuntimeValue>, ProgramEffect) {
    let target = Register::new(0, ValueType::Target);
    let destination = Register::new(1, ValueType::Region);
    let player = Register::new(2, ValueType::Player);
    let targets = Register::new(3, ValueType::TargetSet);
    let count = Register::new(4, ValueType::Int);
    let item = Register::new(5, ValueType::Target);
    let tapped = Register::new(6, ValueType::Bool);
    let operations = vec![Operation::ForEach {
        collection: targets,
        item,
        maximum: 2,
        authority: IterationAuthority::FiniteCollection,
        operations: vec![Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![item, destination, player, tapped],
        }],
    }];
    let mut group = Operation::Simultaneous {
        maximum: 2,
        operations,
    };
    if deferred {
        let Operation::Simultaneous { mut operations, .. } = group else {
            unreachable!()
        };
        operations.push(Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: vec![player, count],
        });
        group = Operation::ProposeZoneMoveThen {
            inputs: vec![target, destination, player, tapped],
            operations,
        };
    }
    let mut capabilities = BTreeSet::from([Capability::ZoneMoveProposal]);
    if deferred {
        capabilities.insert(Capability::DrawProposal);
    }
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, destination, player, targets, count, tapped],
        captures: Vec::new(),
        required_capabilities: capabilities.clone(),
        operations: vec![group, Operation::Return],
    };
    let mut builder = RulesetBuilder::default();
    for capability in capabilities {
        builder.provide_capability(capability);
    }
    let ruleset = builder.freeze().unwrap();
    ruleset.verify(&program).expect("verified grouped effects");
    let targets = [31, 32].map(|id| TargetRef::Object(ObjectId::from_parts(id, 1)));
    let destination = ObjectLocation {
        region: RegionId::from_index(8),
        container: None,
    };
    let player = PlayerId(2);
    let moves = targets
        .iter()
        .cloned()
        .map(|target| EvaluatedZoneMove {
            target,
            destination,
            controller: player,
            enters_tapped: true,
        })
        .collect::<Vec<_>>();
    let expected = if deferred {
        let movement = moves[0].clone();
        let mut effects = moves
            .into_iter()
            .map(EvaluatedProposal::ZoneMove)
            .collect::<Vec<_>>();
        effects.push(EvaluatedProposal::Draw { player, count: 1 });
        ProgramEffect::ZoneMoveThen { movement, effects }
    } else {
        ProgramEffect::Proposal(EvaluatedProposal::ZoneMoveBatch { moves })
    };
    let parameters = vec![
        RuntimeValue::Target(targets[0].clone()),
        RuntimeValue::Region(destination),
        RuntimeValue::Player(player),
        RuntimeValue::TargetSet(targets.to_vec()),
        RuntimeValue::Int(1),
        RuntimeValue::Bool(true),
    ];
    (program, ruleset, parameters, expected)
}

#[test]
fn work_pauses_inside_groups_do_not_emit_partial_results() {
    for deferred in [false, true] {
        let (program, ruleset, parameters, expected) = grouped(deferred);
        let verification = ruleset.verify(&program).unwrap();
        let initial = Continuation::new(
            &program,
            parameters,
            verification.register_count,
            verification.worst_case_work,
        )
        .unwrap();
        let mut drained = initial.clone();
        assert_eq!(
            drained
                .resume(&NoQueries, &ruleset, &program, Mode::Drain)
                .unwrap()
                .effects,
            vec![expected.clone()]
        );
        let mut cursor = initial.clone();
        // Group header + loop header + first proposal: the first move is
        // retained inside the group, not exposed as a partial batch.
        let partial = cursor
            .resume(
                &NoQueries,
                &ruleset,
                &program,
                Mode::Slice {
                    work: 3 + work_price::ITERATION + work_price::PROPOSAL,
                },
            )
            .unwrap();
        assert_eq!(
            partial.stop,
            Stop::Work {
                required: work_price::PROPOSAL
            }
        );
        assert!(partial.effects.is_empty() && !partial.complete);
        if deferred {
            let mut forged = cursor.clone();
            let Some(crate::state::EvaluationGroup::ZoneMoveThen { movement, .. }) =
                &mut forged.cursor.frames[0].group
            else {
                panic!("the deferred move must be buffered");
            };
            movement.enters_tapped = false;
            assert!(forged.validate_for_program(&program, verification).is_err());
        }
        let mut resumed = cursor.clone();
        let group = resumed
            .resume(&NoQueries, &ruleset, &program, Mode::UntilEffect)
            .unwrap();
        assert_eq!(group.effects, vec![expected.clone()]);
        assert_eq!(group.stop, Stop::Effect);
        assert!(
            resumed
                .resume(&NoQueries, &ruleset, &program, Mode::Drain)
                .unwrap()
                .complete
        );
        assert_eq!(resumed, drained);
        for budget in [0, 1, 2, 3, 7, 1_000] {
            let mut cursor = initial.clone();
            assert_eq!(
                sliced(&mut cursor, &program, &ruleset, budget),
                vec![expected.clone()]
            );
            assert_eq!(cursor, drained);
        }
    }
}

#[test]
fn counter_receipt_stops_once_and_only_resumes_with_the_staged_quantity() {
    let target = Register::new(0, ValueType::Target);
    let kind = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    let player = Register::new(3, ValueType::Player);
    let receipt = Register::new(4, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, kind, amount, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CounterChangeProposal,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::ProposeEventWithResult {
                out: receipt,
                kind: ProposalKind::CounterChange,
                inputs: vec![target, kind, amount],
            },
            life_change(player, receipt),
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().unwrap();
    let report = ruleset.verify(&program).unwrap();
    let target = TargetRef::Player(PlayerId(2));
    let tag = vizier_rules::CounterKind::Poison.runtime_tag();
    let mut cursor = Continuation::new(
        &program,
        vec![
            RuntimeValue::Target(target.clone()),
            RuntimeValue::Int(tag),
            RuntimeValue::Int(-5),
            RuntimeValue::Player(PlayerId(1)),
        ],
        report.register_count,
        report.worst_case_work,
    )
    .unwrap();
    assert!(
        cursor
            .clone()
            .resume(&NoQueries, &ruleset, &program, Mode::Drain)
            .is_err()
    );
    let start = cursor.clone();
    let stopped = cursor
        .resume(
            &NoQueries,
            &ruleset,
            &program,
            Mode::SliceUntilEffect { work: 0 },
        )
        .unwrap();
    assert_eq!(
        stopped.stop,
        Stop::Work {
            required: work_price::PROPOSAL_WITH_RESULT
        }
    );
    assert_eq!(cursor, start);
    let change = cursor
        .resume(
            &NoQueries,
            &ruleset,
            &program,
            Mode::SliceUntilEffect {
                work: work_price::PROPOSAL_WITH_RESULT,
            },
        )
        .unwrap();
    assert_eq!(change.stop, Stop::Effect);
    assert_eq!(
        change.effects,
        vec![ProgramEffect::CounterChange {
            target,
            counter_kind: tag,
            amount: -5
        }]
    );
    assert!(
        cursor
            .clone()
            .resume(&NoQueries, &ruleset, &program, Mode::UntilEffect)
            .is_err()
    );
    for actual in [0, 2, 5] {
        let mut resumed = cursor.clone();
        resumed
            .registers
            .insert(receipt.index, RuntimeValue::Int(actual));
        resumed.validate_for_program(&program, report).unwrap();
        let suffix = resumed
            .resume(&NoQueries, &ruleset, &program, Mode::Drain)
            .unwrap();
        assert_eq!(suffix.stop, Stop::Complete);
        assert_eq!(
            suffix.effects,
            vec![ProgramEffect::LifeChange {
                player: PlayerId(1),
                amount: actual
            }]
        );
        assert_eq!(resumed.remaining_work(), 0);
    }
}
