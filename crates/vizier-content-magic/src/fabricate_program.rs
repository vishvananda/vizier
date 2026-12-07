//! CR 702.123: the choice belongs to resolution, and an absent source makes Servos.
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DecisionKind, IR_VERSION,
    Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind, Register, SelectorKind,
    ValueType,
};

#[must_use]
pub fn program(amount: i64) -> Option<Program> {
    if !(0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&amount) {
        return None;
    }
    let controller = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let token = Register::new(2, ValueType::Definition);
    let battlefield = Register::new(3, ValueType::Region);
    let present = Register::new(4, ValueType::Bool);
    let quantity = Register::new(5, ValueType::Int);
    let options = Register::new(6, ValueType::DecisionOptionSet);
    let answer = Register::new(7, ValueType::Bool);
    let target = Register::new(8, ValueType::Target);
    let counter = Register::new(9, ValueType::Int);
    let create = Operation::ProposeEvent {
        kind: ProposalKind::CreateToken,
        inputs: vec![token, controller, quantity],
    };
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![controller, source, token],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::ControllerAtCreation,
            value_type: ValueType::Player,
        }],
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::PlayerDecision,
            Capability::CounterChangeProposal,
            Capability::CreateTokenProposal,
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: controller,
            },
            Operation::ConstInt {
                out: quantity,
                value: amount,
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::Query {
                out: present,
                kind: QueryKind::ObjectInRegion,
                inputs: vec![source, battlefield],
            },
            Operation::If {
                condition: present,
                then_operations: vec![
                    Operation::Select {
                        out: options,
                        selector: SelectorKind::BooleanOptions,
                        inputs: Vec::new(),
                        maximum: 2,
                    },
                    Operation::Choose {
                        out: answer,
                        player: controller,
                        options,
                        kind: DecisionKind::Boolean,
                        continuation_slot: 0,
                        maximum: 1,
                    },
                    Operation::If {
                        condition: answer,
                        then_operations: vec![
                            Operation::AsTarget {
                                out: target,
                                input: source,
                            },
                            Operation::ConstInt {
                                out: counter,
                                value: crate::CounterKind::PlusOnePlusOne.runtime_tag(),
                            },
                            Operation::ProposeEvent {
                                kind: ProposalKind::CounterChange,
                                inputs: vec![target, counter, quantity],
                            },
                        ],
                        else_operations: vec![create.clone()],
                    },
                ],
                else_operations: vec![create],
            },
            Operation::Return,
        ],
    })
}

/// Rendering accepts exactly the mechanic's executable graph, including both branches.
#[must_use]
pub fn decode(candidate: &Program) -> Option<i64> {
    let Operation::ConstInt { value, .. } = candidate.operations.get(1)? else {
        return None;
    };
    (program(*value)?.eq(candidate)).then_some(*value)
}
