//! Ordered draw after damage from a creature captured by casting payment.
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

// The target is announced first. The body binds the paid creature for
// the damage query and the controller on the first read by the draw.
// This layout also lets a recipient resume an in-flight prevention choice.
const TARGET: Register = Register::new(0, ValueType::Target);
const PAID_CREATURE: Register = Register::new(1, ValueType::Object);
const POWER: Register = Register::new(2, ValueType::Int);
const ZERO: Register = Register::new(3, ValueType::Int);
const DAMAGE: Register = Register::new(4, ValueType::Int);
const CONTROLLER: Register = Register::new(5, ValueType::Player);
const DRAW: Register = Register::new(6, ValueType::Int);
const CAPABILITIES: [Capability; 4] = [
    Capability::TargetValidation,
    Capability::StateQuery,
    Capability::DamageProposal,
    Capability::DrawProposal,
];

/// Number of read-only instructions before the damage proposal.
pub const DAMAGE_PREFIX: usize = 4;

#[must_use]
pub fn program(cards: u16) -> Program {
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![TARGET, PAID_CREATURE, CONTROLLER],
        captures: Vec::new(),
        required_capabilities: CAPABILITIES.into(),
        operations: vec![
            Operation::ValidateTarget {
                target: TARGET,
                target_spec: 1,
            },
            Operation::Query {
                out: POWER,
                kind: QueryKind::ObjectPower,
                inputs: vec![PAID_CREATURE],
            },
            Operation::ConstInt {
                out: ZERO,
                value: 0,
            },
            Operation::CheckedSubtractFloorZero {
                out: DAMAGE,
                left: POWER,
                right: ZERO,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![TARGET, DAMAGE],
            },
            Operation::ConstInt {
                out: DRAW,
                value: i64::from(cards),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![CONTROLLER, DRAW],
            },
            Operation::Return,
        ],
    }
}

/// Verify the read-only prefix, recipient bindings and unconditional draw tail.
#[must_use]
pub fn decode(program: &Program) -> Option<(Register, u16)> {
    let [
        Operation::ValidateTarget {
            target: TARGET,
            target_spec: 1,
        },
        Operation::Query {
            out: POWER,
            kind: QueryKind::ObjectPower,
            inputs,
        },
        Operation::ConstInt {
            out: ZERO,
            value: 0,
        },
        Operation::CheckedSubtractFloorZero {
            out: DAMAGE,
            left: POWER,
            right: ZERO,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: damage,
        },
        Operation::ConstInt {
            out: DRAW,
            value: cards,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: draw,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if inputs != &[PAID_CREATURE]
        || damage != &[TARGET, DAMAGE]
        || draw != &[CONTROLLER, DRAW]
        || program.kind != ProgramKind::Resolution
        || program.parameters != [TARGET, PAID_CREATURE, CONTROLLER]
        || !program.captures.is_empty()
        || program.required_capabilities.len() != CAPABILITIES.len()
        || !CAPABILITIES
            .iter()
            .all(|capability| program.required_capabilities.contains(capability))
    {
        return None;
    }
    let cards = u16::try_from(*cards).ok()?;
    (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        .contains(&cards)
        .then_some((PAID_CREATURE, cards))
}
