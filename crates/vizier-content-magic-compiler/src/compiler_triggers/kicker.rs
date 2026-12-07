//! Entering-the-battlefield effects that depend on the spell's kicker payment.

use super::event_ast::{ZoneChangeTriggerParts, zone_change_effect_trigger_ast};
use crate::{
    AbilityAst, AbilityZone, EffectSpec, TriggerConditionSpec, TriggerControllerScope,
    TriggerSubject,
};

pub(crate) fn kicked_entry(
    effect: EffectSpec,
    targets: Vec<crate::TargetSpec>,
    mechanic: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    let mut ast = zone_change_effect_trigger_ast(
        ZoneChangeTriggerParts {
            from_zone: None,
            to_zone: Some(AbilityZone::Battlefield),
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            permanent_types: Vec::new(),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
        },
        None,
        effect,
    );
    let AbilityAst::TriggeredEffects {
        trigger,
        targets: selected,
        ..
    } = &mut ast
    else {
        unreachable!("zone change helper builds a trigger");
    };
    trigger.intervening_condition = Some(TriggerConditionSpec::SourceWasKicked);
    *selected = targets;
    (ast, "trigger.source_enters_if_kicked", mechanic)
}
