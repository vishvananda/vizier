use vizier_content_magic::{
    EffectSpec, SourceTapCondition, StructuredAbility, TriggerControllerScope, TriggerPlayer,
    TriggerStep,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::super::{ability_ordinal, boolean_operand, positive_i64_operand};
use crate::ComplianceError;

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("draw_step_active_player_draw", [count, requires_untapped_source]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    let count = u32::try_from(positive_i64_operand(count, "local trigger draw count")?)
        .map_err(|_| ComplianceError::invalid("local trigger draw count is too large"))?;
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: super::step_trigger_ast(
            TriggerStep::Draw,
            TriggerControllerScope::Any,
            if boolean_operand(requires_untapped_source)? {
                SourceTapCondition::Untapped
            } else {
                SourceTapCondition::Any
            },
            EffectSpec::TriggerPlayerDraw {
                player: TriggerPlayer::ActivePlayer,
                count,
            },
        ),
    }))
}
