//! "If you do or if [another condition], [effect]" (rules 118.12 and 608.2c).
//! The effect follows the payment, and a refusal asks the other condition.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

/// The test of the payment alone and what a refusal then does. `None` is
/// every condition that is no choice between the payment and other facts.
pub(super) fn split(
    condition: &ir::Condition,
    result: &ir::ResultId,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<(ir::Condition, ir::Program)> {
    let ir::Condition::AnyOf(parts) = condition else {
        return None;
    };
    let [paid @ ir::Condition::PaymentChosen(payment), other] = parts.as_slice() else {
        return None;
    };
    (payment.0 == result.0 && otherwise.instructions.is_empty()).then(|| {
        let asked = ir::Instruction::If {
            condition: other.clone(),
            then: then.clone(),
            otherwise: otherwise.clone(),
        };
        (
            paid.clone(),
            ir::Program {
                instructions: vec![asked],
            },
        )
    })
}
