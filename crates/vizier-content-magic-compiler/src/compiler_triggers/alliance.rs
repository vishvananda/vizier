//! Alliance has no intrinsic rules meaning (CR 207.2c). Its printed
//! creature-entry condition uses the ordinary zone-change trigger owner.
use super::event_ast::{ZoneChangeTriggerParts, zone_change_effects_trigger_ast};
use crate::{
    AbilityAst, AbilityZone, EffectDuration, EffectSpec, PermanentType, TargetSpec,
    TriggerControllerScope, TriggerSubject,
};

pub(crate) fn entry_trigger(
    targets: Vec<TargetSpec>,
    effects: Vec<EffectSpec>,
    duration: Option<EffectDuration>,
) -> AbilityAst {
    let mut ast = zone_change_effects_trigger_ast(
        ZoneChangeTriggerParts {
            from_zone: None,
            to_zone: Some(AbilityZone::Battlefield),
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            permanent_types: vec![PermanentType::Creature],
            controller_scope: TriggerControllerScope::SourceController,
            exclude_source: true,
            subject: TriggerSubject::Any,
        },
        None,
        effects,
    );
    if let AbilityAst::TriggeredEffects {
        targets: slots,
        duration: span,
        ..
    } = &mut ast
    {
        *slots = targets;
        *span = duration;
    }
    ast
}

#[cfg(test)]
pub(crate) mod tests;
