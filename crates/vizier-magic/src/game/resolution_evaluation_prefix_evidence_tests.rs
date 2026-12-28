//! Historical output permission needs public operands and a pinned query kind.

use super::prefix_evidence::Evidence;
use crate::SemanticScalarQueryObservation;
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::state::{EvaluationContinuation, EvaluationValue, ProgramEvaluation};
use std::collections::{BTreeSet, VecDeque};
use vizier_core::PlayerId;
use vizier_rules::{Operation, Program, QueryKind, Register, ValueType};

fn fixture(kind: QueryKind) -> (Program, ProgramEvaluation) {
    let player = Register::new(0, ValueType::Player);
    let mask = Register::new(1, ValueType::Int);
    let out = Register::new(2, ValueType::Int);
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: vizier_rules::ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: mask,
                value: 1,
            },
            Operation::Query {
                kind,
                out,
                inputs: if kind == QueryKind::ControlledBasicLandCount {
                    vec![player, mask]
                } else {
                    vec![player]
                },
            },
        ],
    };
    let mut continuation =
        EvaluationContinuation::new(&program, vec![EvaluationValue::Player(PlayerId(1))], 3, 100)
            .unwrap();
    continuation.registers.values[1] = Some(EvaluationValue::Int(1));
    continuation.registers.values[2] = Some(EvaluationValue::Int(10));
    (
        program,
        ProgramEvaluation {
            caller: None,
            program: vizier_content_magic::ProgramId::from_index(0),
            continuation,
            requests: VecDeque::new(),
            splice_ordinal: None,
            mode_ordinal: None,
            completed_mode_credit: 0,
            clash_replenished_work: 0,
            completed_vote: None,
            entry_copy_answers: Vec::new(),
            awaits_discard_placement: false,
        },
    )
}

#[test]
fn public_queries_recover_only_changed_results_and_replay_the_same_evidence() {
    for kind in [
        QueryKind::PlayerLifeTotal,
        QueryKind::PlayerHandSize,
        QueryKind::ControlledBasicLandCount,
        QueryKind::ControlledSnowLandCount,
    ] {
        let (program, mut evaluation) = fixture(kind);
        let current = evaluation.clone();
        let mut retained = evaluation.clone();
        retained.continuation.registers.values[2] = Some(EvaluationValue::Int(9));
        let mut evidence = Evidence::Recover {
            retained: &retained,
            observations: Vec::new(),
        };
        evidence
            .query(&program, 1, PlayerId(1), &mut evaluation)
            .unwrap();
        assert_eq!(evaluation, retained);
        let observations = evidence.finish().unwrap();
        assert_eq!(
            observations,
            vec![SemanticScalarQueryObservation {
                instruction: 1,
                player: PlayerId(1),
                value: 9,
            }]
        );
        let mut replayed = current.clone();
        let mut evidence = Evidence::Replay {
            observations: &observations,
            next: 0,
        };
        evidence
            .query(&program, 1, PlayerId(1), &mut replayed)
            .unwrap();
        assert_eq!(replayed, retained);
        evidence.finish().unwrap();
        let mut unchanged = current.clone();
        let mut evidence = Evidence::Recover {
            retained: &current,
            observations: Vec::new(),
        };
        evidence
            .query(&program, 1, PlayerId(1), &mut unchanged)
            .unwrap();
        assert!(evidence.finish().unwrap().is_empty());
    }
}

#[test]
fn query_evidence_rejects_private_operands_invalid_outputs_and_uncovered_history() {
    for mutation in 0..7 {
        let (mut program, mut evaluation) = fixture(QueryKind::PlayerHandSize);
        let observations = [SemanticScalarQueryObservation {
            instruction: 1,
            player: PlayerId(1),
            value: if mutation == 0 { -1 } else { 9 },
        }];
        match mutation {
            0 => {}
            1 => program.parameters.clear(),
            2 => {
                evaluation.continuation.registers.values[0] =
                    Some(EvaluationValue::Player(PlayerId(2)));
            }
            3 => {
                evaluation.continuation.state.invalid_registers.insert(2);
            }
            4 => {
                evaluation.continuation.state.invalid_registers.insert(0);
            }
            5 => {
                let Operation::Query { kind, .. } = &mut program.operations[1] else {
                    unreachable!()
                };
                *kind = QueryKind::PlayerDamageThisTurn;
            }
            6 => {
                let Operation::Query { out, .. } = &mut program.operations[1] else {
                    unreachable!()
                };
                out.value_type = ValueType::Bool;
            }
            _ => unreachable!(),
        }
        let mut evidence = Evidence::Replay {
            observations: &observations,
            next: 0,
        };
        assert!(
            evidence
                .query(&program, 1, PlayerId(1), &mut evaluation)
                .is_err(),
            "mutation {mutation}"
        );
    }
    // A derived or privately selected subtype mask cannot qualify as a public
    // basic-land query operand, even if its current numeric result looks public.
    let (mut program, mut evaluation) = fixture(QueryKind::ControlledBasicLandCount);
    program.operations[0] = Operation::ConstBool {
        out: Register::new(3, ValueType::Bool),
        value: true,
    };
    let observations = [SemanticScalarQueryObservation {
        instruction: 1,
        player: PlayerId(1),
        value: 9,
    }];
    let mut evidence = Evidence::Replay {
        observations: &observations,
        next: 0,
    };
    assert!(
        evidence
            .query(&program, 1, PlayerId(1), &mut evaluation)
            .is_err()
    );
}
