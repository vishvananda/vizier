//! Decode fixed local counts into the shared ordered draw/discard effect.
use super::{
    ComplianceError, EffectPrimitive, EffectRecipient, EffectSpec, positive_u32_operand, proto,
};

pub(super) fn effect(
    draw_count: &proto::Value,
    discard_count: &proto::Value,
) -> Result<EffectSpec, ComplianceError> {
    Ok(EffectSpec::Primitive(
        EffectPrimitive::draw_then_discard_chosen(
            u16::try_from(positive_u32_operand(draw_count, "local draw count")?)
                .map_err(|_| ComplianceError::invalid("local draw count exceeds 16 bits"))?,
            u16::try_from(positive_u32_operand(discard_count, "local discard count")?)
                .map_err(|_| ComplianceError::invalid("local discard count exceeds 16 bits"))?,
            EffectRecipient::AbilityController,
        ),
    ))
}
