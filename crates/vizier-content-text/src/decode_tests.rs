use std::collections::BTreeSet;

use crate::{ProgramDecoder, ProgramShapeError};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, DurationKind, IR_VERSION, Operation, Program, ProgramKind,
    ProposalKind, Register, ValueType,
};

fn program(operations: Vec<Operation>) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations,
    }
}

#[test]
fn constants_follow_program_operands_and_preserve_scope() {
    let integer = Register::new(0, ValueType::Int);
    let boolean = Register::new(1, ValueType::Bool);
    let duration = Register::new(2, ValueType::Duration);
    let nested = Register::new(3, ValueType::Int);
    for amount in [2, 13] {
        let program = program(vec![
            Operation::ConstInt {
                out: integer,
                value: amount,
            },
            Operation::ConstBool {
                out: boolean,
                value: true,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::Permanent,
            },
            Operation::If {
                condition: boolean,
                then_operations: vec![Operation::ConstInt {
                    out: nested,
                    value: 99,
                }],
                else_operations: Vec::new(),
            },
        ]);
        let decoder = ProgramDecoder::new(&program).unwrap();
        assert_eq!(decoder.integer(integer), Ok(amount));
        assert_eq!(decoder.boolean(boolean), Ok(true));
        assert_eq!(decoder.duration(duration), Ok(DurationKind::Permanent));
        assert_eq!(decoder.integers().len(), 1);
        assert_eq!(decoder.booleans().len(), 1);
        assert_eq!(decoder.durations().len(), 1);
        assert_eq!(
            decoder.integer(nested),
            Err(ProgramShapeError("constant integer action input"))
        );
        assert!(decoder.boolean(integer).is_err());
        assert!(decoder.duration(integer).is_err());
    }
}

#[test]
fn duplicate_constants_preserve_refusal_diagnostics() {
    for (operation, error) in [
        (
            Operation::ConstInt {
                out: Register::new(0, ValueType::Int),
                value: 2,
            },
            "single-assignment integer constants",
        ),
        (
            Operation::ConstBool {
                out: Register::new(0, ValueType::Bool),
                value: true,
            },
            "single-assignment boolean constants",
        ),
        (
            Operation::ConstDuration {
                out: Register::new(0, ValueType::Duration),
                value: DurationKind::Permanent,
            },
            "single-assignment duration constants",
        ),
    ] {
        let program = program(vec![operation.clone(), operation]);
        assert_eq!(
            ProgramDecoder::new(&program).err(),
            Some(ProgramShapeError(error))
        );
    }
}

#[test]
fn typed_proposals_and_actions_require_exactly_one_matching_operation() {
    let amount = Register::new(0, ValueType::Int);
    let proposal = Operation::ProposeEvent {
        kind: ProposalKind::Draw,
        inputs: vec![amount],
    };
    let action_kind = ActionKind::CreateCombatDamagePrevention;
    let action = Operation::ApplyAction {
        kind: action_kind,
        inputs: vec![amount],
        continuation_slot: None,
        item_bound: 1,
    };
    // These are shape fixtures, not verified executable programs: signature
    // validation belongs to the IR verifier, not this renderer helper.
    for count in 0..=2 {
        let program = program(
            (0..count)
                .flat_map(|_| [proposal.clone(), action.clone()])
                .collect(),
        );
        let decoder = ProgramDecoder::new(&program).unwrap();
        if count == 1 {
            assert_eq!(
                decoder.unique_proposal(ProposalKind::Draw),
                Ok([amount].as_slice())
            );
            assert_eq!(decoder.unique_action(action_kind), Ok([amount].as_slice()));
        } else {
            assert_eq!(
                decoder.unique_proposal(ProposalKind::Draw),
                Err(ProgramShapeError("one expected typed event proposal"))
            );
            assert_eq!(
                decoder.unique_action(action_kind),
                Err(ProgramShapeError("one expected typed action"))
            );
        }
        assert!(decoder.unique_proposal(ProposalKind::Damage).is_err());
    }
}

#[test]
fn captures_require_the_requested_tag_and_type() {
    let value = Register::new(0, ValueType::Int);
    for count in 0..=2 {
        let program = program(vec![
            Operation::Capture {
                capture_tag: 7,
                value
            };
            count
        ]);
        let decoder = ProgramDecoder::new(&program).unwrap();
        assert_eq!(decoder.captured_register(7).is_ok(), count == 1);
        assert_eq!(
            decoder.require_capture(7, ValueType::Int).is_ok(),
            count == 1
        );
        assert!(decoder.require_capture(7, ValueType::Bool).is_err());
        assert!(decoder.captured_register(8).is_err());
    }
}

#[test]
fn target_and_player_guards_use_exact_register_identity() {
    let target = Register::new(0, ValueType::Target);
    let other_target = Register::new(1, ValueType::Target);
    let player = Register::new(2, ValueType::Player);
    let mut program = program(vec![Operation::ValidateTarget {
        target,
        target_spec: 3,
    }]);
    program.parameters = vec![target, player];
    let decoder = ProgramDecoder::new(&program).unwrap();
    assert_eq!(decoder.require_validated_target(target), Ok(()));
    assert_eq!(
        decoder.require_validated_target(other_target),
        Err(ProgramShapeError("validated action target"))
    );
    assert_eq!(decoder.require_player_parameter(player), Ok(()));
    assert_eq!(
        decoder.require_player_parameter(target),
        Err(ProgramShapeError("player program parameter"))
    );
    assert!(
        decoder
            .require_player_parameter(Register::new(3, ValueType::Player))
            .is_err()
    );
}
