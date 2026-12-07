use vizier_rules::{IntegerDivisionRounding, Operation, ProposalKind, QueryKind, Register};

/// Dataflow of a nonnegative fraction of a player's life, proposed as life loss.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifeFraction {
    pub divisor: u16,
    pub rounding: IntegerDivisionRounding,
}

/// Consume the entire arithmetic body, including its clamp, sign and recipient.
/// Register numbers are incidental; every producer/consumer link must agree.
#[must_use]
pub fn decode_life_fraction(operations: &[Operation], player: Register) -> Option<LifeFraction> {
    let [
        Operation::Query {
            out: life,
            kind: QueryKind::PlayerLifeTotal,
            inputs: life_inputs,
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CheckedSubtractFloorZero {
            out: nonnegative,
            left,
            right,
        },
        Operation::ConstInt {
            out: divisor,
            value,
        },
        Operation::CheckedDivide {
            out: loss,
            dividend,
            divisor: divisor_input,
            rounding,
        },
        Operation::CheckedNegate {
            out: signed_loss,
            input: loss_input,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs,
        },
    ] = operations
    else {
        return None;
    };
    if life_inputs.as_slice() != [player]
        || left != life
        || right != zero
        || dividend != nonnegative
        || divisor_input != divisor
        || loss_input != loss
        || inputs.as_slice() != [player, *signed_loss]
        || *value <= 0
    {
        return None;
    }
    Some(LifeFraction {
        divisor: u16::try_from(*value).ok()?,
        rounding: *rounding,
    })
}
