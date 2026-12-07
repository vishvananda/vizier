use vizier_content_magic::{EffectSpec, StructuredAbility, TargetSpecPredicate, TriggerSubject};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ability_ordinal, damage_trigger_ast, positive_i64_operand};
use crate::ComplianceError;

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("damage_opponent_random_discard", [count]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    let count = positive_i64_operand(count, "local random discard count")?;
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: damage_trigger_ast(
            TriggerSubject::Source,
            Some(TargetSpecPredicate::OpponentPlayer),
            EffectSpec::RandomDiscard {
                count: vizier_content_magic::NumberExpr::Constant(count),
                recipient: vizier_content_magic::EffectRecipient::TriggerEventPlayer,
            },
        ),
    }))
}
