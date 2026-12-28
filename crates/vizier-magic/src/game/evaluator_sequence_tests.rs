use crate::game::evaluator::EvaluationContinuationExt as _;
use std::collections::BTreeSet;

use vizier_content_magic::PermanentType;
use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, Operation,
    Program, ProgramKind, QueryKind, Register, Ruleset, RulesetBuilder, ValueType,
};

use super::sequence::{Continuation, Mode};
use super::tests::{FixedStateQueries, NoQueries, life_change};
use super::{ProgramEffect, RuntimeValue};

#[path = "evaluator_sequence_damage_tests.rs"]
mod damage_tests;
#[path = "evaluator_sequence_work_tests.rs"]
mod work_tests;

fn draw_branch(player: Register, kind: PermanentType, slot: u16) -> Vec<Operation> {
    let mask = Register::new(4, ValueType::Int);
    let zero = Register::new(5, ValueType::Int);
    let result = Register::new(6, ValueType::Int);
    vec![
        Operation::ConstInt {
            out: mask,
            value: i64::from(kind.runtime_bit()),
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CheckedAdd {
            out: result,
            left: mask,
            right: zero,
        },
        Operation::ApplyAction {
            kind: ActionKind::DrawRevealDiscardUnlessCardTypes,
            inputs: vec![player, result],
            continuation_slot: Some(slot),
            item_bound: 1,
        },
    ]
}

fn program() -> (Program, Ruleset) {
    let players = Register::new(0, ValueType::PlayerSet);
    let branch = Register::new(1, ValueType::Bool);
    let player = Register::new(2, ValueType::Player);
    let prior_life = Register::new(3, ValueType::Int);
    let current_life = Register::new(7, ValueType::Int);
    let amount = Register::new(8, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![players, branch],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::DrawProposal,
            Capability::CoreAction(ActionKind::DrawRevealDiscardUnlessCardTypes),
            Capability::LifeChangeProposal,
            Capability::StateQuery,
        ]),
        operations: vec![
            Operation::ForEach {
                collection: players,
                item: player,
                maximum: 4,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Query {
                        out: prior_life,
                        kind: QueryKind::PlayerLifeTotal,
                        inputs: vec![player],
                    },
                    Operation::If {
                        condition: branch,
                        then_operations: draw_branch(player, PermanentType::Land, 0),
                        else_operations: draw_branch(player, PermanentType::Artifact, 1),
                    },
                    Operation::Query {
                        out: current_life,
                        kind: QueryKind::PlayerLifeTotal,
                        inputs: vec![player],
                    },
                    Operation::CheckedAdd {
                        out: amount,
                        left: prior_life,
                        right: current_life,
                    },
                    life_change(player, amount),
                ],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("draw sequence ruleset");
    ruleset
        .verify(&program)
        .expect("verified draw loop and branches");
    (program, ruleset)
}

fn continuation(program: &Program, ruleset: &Ruleset, branch: bool) -> Continuation {
    let verification = ruleset.verify(program).expect("verified sequence");
    Continuation::new(
        program,
        vec![
            RuntimeValue::PlayerSet(vec![PlayerId(1), PlayerId(2)]),
            RuntimeValue::Bool(branch),
        ],
        verification.register_count,
        verification.worst_case_work,
    )
    .expect("initial cursor")
}

#[test]
fn paused_draw_retains_branch_loop_and_evaluated_registers() {
    let (program, ruleset) = program();
    for branch in [false, true] {
        let mut cursor = continuation(&program, &ruleset, branch);
        let draw = cursor
            .resume(&NoQueries, &ruleset, &program, Mode::UntilEffect)
            .unwrap();
        assert!(!draw.complete && !draw.fizzled);
        assert_eq!(
            draw.effects,
            vec![ProgramEffect::DrawRevealDiscardUnlessCardTypes {
                player: PlayerId(1),
                allowed_type_mask: if branch {
                    PermanentType::Land
                } else {
                    PermanentType::Artifact
                }
                .runtime_bit(),
            }]
        );
        // Restore the typed state between instructions. Later queries see the
        // new host state, while the earlier life operand retains its value.
        let mut restored = cursor.clone();
        let life = restored
            .resume(&FixedStateQueries, &ruleset, &program, Mode::UntilEffect)
            .unwrap();
        assert_eq!(
            life.effects,
            vec![ProgramEffect::LifeChange {
                player: PlayerId(1),
                amount: 23
            }]
        );
        assert!(!life.complete && !life.fizzled);
        let remainder = restored
            .resume(&FixedStateQueries, &ruleset, &program, Mode::Drain)
            .unwrap();
        assert!(remainder.complete && !remainder.fizzled);
        assert_eq!(
            remainder.effects,
            vec![
                ProgramEffect::DrawRevealDiscardUnlessCardTypes {
                    player: PlayerId(2),
                    allowed_type_mask: if branch {
                        PermanentType::Land
                    } else {
                        PermanentType::Artifact
                    }
                    .runtime_bit(),
                },
                ProgramEffect::LifeChange {
                    player: PlayerId(2),
                    amount: 26
                },
            ]
        );
    }
}

#[test]
fn resumed_control_flow_matches_drained_effects_and_work() {
    crate::game::resolution_evaluation::clash::tests::placement_answers_preserve_both_revealed_facts_until_the_last_answer();
    crate::game::resolution_evaluation::clash_work::tests::repetitions_preserve_charges_across_decisions_and_work_slices();
    let (program, ruleset) = program();
    for branch in [false, true] {
        let mut cursor = continuation(&program, &ruleset, branch);
        let mut uninterrupted = cursor.clone();
        let drained = uninterrupted
            .resume(&NoQueries, &ruleset, &program, Mode::Drain)
            .unwrap();
        assert!(drained.complete && !drained.fizzled);
        let mut effects = Vec::new();
        let mut complete = false;
        for _ in 0..5 {
            let chunk = cursor
                .resume(&NoQueries, &ruleset, &program, Mode::UntilEffect)
                .unwrap();
            effects.extend(chunk.effects);
            assert!(!chunk.fizzled);
            complete = chunk.complete;
            if complete {
                break;
            }
            cursor = cursor.clone();
        }
        assert!(complete, "four effects and one terminal resume");
        assert_eq!(effects, drained.effects);
        assert_eq!(cursor.remaining_work(), uninterrupted.remaining_work());
        let completed_cursor = cursor.clone();
        let retry = cursor
            .resume(&NoQueries, &ruleset, &program, Mode::UntilEffect)
            .unwrap();
        assert!(retry.complete && retry.effects.is_empty());
        assert_eq!(cursor, completed_cursor, "completed resume charges no work");
    }
}

#[test]
fn returning_inside_an_iteration_retires_all_frames() {
    for branch in [false, true] {
        let (mut program, ruleset) = program();
        let Operation::ForEach { operations, .. } = &mut program.operations[0] else {
            unreachable!()
        };
        let Operation::If {
            then_operations,
            else_operations,
            ..
        } = &mut operations[1]
        else {
            unreachable!()
        };
        // The unselected branch can continue, so the following instructions
        // remain reachable in this verified program.
        if branch {
            then_operations.push(Operation::Return);
        } else {
            else_operations.push(Operation::Return);
        }
        let mut cursor = continuation(&program, &ruleset, branch);
        assert_eq!(
            cursor
                .resume(&NoQueries, &ruleset, &program, Mode::UntilEffect)
                .unwrap()
                .effects
                .len(),
            1
        );
        let finished = cursor
            .resume(&NoQueries, &ruleset, &program, Mode::UntilEffect)
            .unwrap();
        assert!(finished.complete && finished.effects.is_empty() && !finished.fizzled);
        let mut drained = continuation(&program, &ruleset, branch);
        assert_eq!(
            drained
                .resume(&NoQueries, &ruleset, &program, Mode::Drain)
                .unwrap()
                .effects
                .len(),
            1
        );
        assert_eq!(cursor, drained);
    }
}

#[test]
fn failed_evaluation_cannot_resume_past_an_unexecuted_operation() {
    let (program, ruleset) = program();
    let report = ruleset.verify(&program).unwrap();
    let mut cursor = Continuation::new(
        &program,
        vec![
            RuntimeValue::PlayerSet(vec![PlayerId(1)]),
            RuntimeValue::Bool(true),
        ],
        report.register_count,
        0,
    )
    .unwrap();
    assert!(matches!(
        cursor.resume(&NoQueries, &ruleset, &program, Mode::UntilEffect),
        Err(super::EvaluationError::WorkBudgetExhausted { remaining: 0, .. })
    ));
    let failed = cursor.clone();
    assert!(
        cursor
            .resume(&NoQueries, &ruleset, &program, Mode::Drain)
            .is_err()
    );
    assert_eq!(cursor, failed);
}
