use vizier_content_magic::{
    AbilityAst, EffectRecipient, EffectSpec, NumberExpr, ScheduleBoundaryKind, ScheduleStep,
};

pub(super) fn effect() -> EffectSpec {
    EffectSpec::ScheduleEffect {
        unless_paid: None,
        boundary: ScheduleBoundaryKind::any(ScheduleStep::Upkeep),
        effect: vizier_content_magic::ScheduledPayload::Resolve(Box::new(EffectSpec::Primitive(
            vizier_content_magic::EffectPrimitive::Draw {
                recipient: EffectRecipient::AbilityController,
                count: NumberExpr::Constant(1),
            },
        ))),
    }
}

pub(super) fn spell_ast() -> AbilityAst {
    super::spell_without_targets(vec![effect()])
}
