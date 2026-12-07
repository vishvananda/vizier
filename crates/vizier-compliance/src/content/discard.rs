use vizier_content_magic::{AbilityAst, EffectRecipient, EffectSpec, TargetSpecPredicate};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;
use crate::content_support::{composed_spell, nonnegative_number_expr_operand, one_target};

pub(super) fn structured(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    if operation.operation_key != "random_discard" {
        return Ok(None);
    }
    let [count] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local random discard requires one nonnegative count",
        ));
    };
    Ok(Some(composed_spell(
        vec![one_target(TargetSpecPredicate::Player)],
        vec![EffectSpec::RandomDiscard {
            count: nonnegative_number_expr_operand(count, "local random discard count")?,
            recipient: EffectRecipient::Target,
        }],
        None,
    )))
}
