use vizier_rules::{
    IntegerDivisionRounding, Operation, ProposalKind, QueryKind, Register, ValueType,
};

pub(crate) fn loss_operations(
    player: Register,
    first_integer: u16,
    divisor_value: u16,
    rounding: IntegerDivisionRounding,
) -> Vec<Operation> {
    let integer = |offset| {
        Register::new(
            first_integer
                .checked_add(offset)
                .expect("compiler fraction register bound"),
            ValueType::Int,
        )
    };
    let [life, zero, nonnegative, divisor, loss, signed_loss] = [0, 1, 2, 3, 4, 5].map(integer);
    vec![
        Operation::Query {
            out: life,
            kind: QueryKind::PlayerLifeTotal,
            inputs: vec![player],
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CheckedSubtractFloorZero {
            out: nonnegative,
            left: life,
            right: zero,
        },
        Operation::ConstInt {
            out: divisor,
            value: i64::from(divisor_value),
        },
        Operation::CheckedDivide {
            out: loss,
            dividend: nonnegative,
            divisor,
            rounding,
        },
        Operation::CheckedNegate {
            out: signed_loss,
            input: loss,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![player, signed_loss],
        },
    ]
}

/// Resolve life loss against the player captured by the combat damage trigger.
pub(super) fn captured_player_loss(
    divisor: u16,
    rounding: IntegerDivisionRounding,
) -> Option<vizier_rules::Program> {
    vizier_content_magic::life_fraction_phrase(divisor, rounding)?;
    let player = Register::new(0, ValueType::Player);
    let mut operations = loss_operations(player, 1, divisor, rounding);
    operations.push(Operation::Return);
    Some(vizier_rules::Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: vizier_rules::ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([
            vizier_rules::Capability::StateQuery,
            vizier_rules::Capability::LifeChangeProposal,
        ]),
        operations,
    })
}
