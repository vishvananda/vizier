use super::required;
use std::collections::BTreeSet;
use vizier_rules::{Operation, Program, ProgramKind, ProposalKind, Register, ValueType};

fn program(operations: Vec<Operation>) -> Program {
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations,
    }
}

fn result(kind: ProposalKind) -> Operation {
    Operation::ProposeEventWithResult {
        out: Register::new(0, ValueType::ObjectSet),
        kind,
        inputs: Vec::new(),
    }
}

#[test]
fn creation_results_require_staging_in_nested_blocks() {
    for kind in [ProposalKind::CreateToken, ProposalKind::CreateTokenCopy] {
        assert!(required(&program(vec![result(kind)])));
        for in_then in [true, false] {
            let operation = result(kind);
            let (then_operations, else_operations) = if in_then {
                (vec![operation], Vec::new())
            } else {
                (Vec::new(), vec![operation])
            };
            assert!(required(&program(vec![Operation::If {
                condition: Register::new(1, ValueType::Bool),
                then_operations,
                else_operations,
            }])));
        }
        assert!(required(&program(vec![Operation::Simultaneous {
            maximum: 1,
            operations: vec![Operation::If {
                condition: Register::new(1, ValueType::Bool),
                then_operations: vec![result(kind)],
                else_operations: Vec::new(),
            }],
        }])));
    }
    assert!(!required(&program(vec![Operation::If {
        condition: Register::new(1, ValueType::Bool),
        then_operations: vec![result(ProposalKind::ZoneMove)],
        else_operations: vec![Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs: Vec::new(),
        }],
    }])));
}
