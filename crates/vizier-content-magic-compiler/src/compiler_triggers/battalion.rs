//! Battalion is an ability word; its simultaneous attack clause owns the rule.

use crate::{AbilityAst, EffectSpec, TriggerSubject};

pub(crate) fn trigger(
    targets: Vec<crate::TargetSpec>,
    effects: Vec<EffectSpec>,
    duration: Option<crate::EffectDuration>,
) -> AbilityAst {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::Any,
        crate::SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::AttackersDeclared;
    trigger.step = None;
    trigger.subject = TriggerSubject::SourceWithTwoOtherAttackers;
    AbilityAst::TriggeredEffects {
        trigger: Box::new(trigger),
        active_zones: vec![crate::AbilityZone::Battlefield],
        targets,
        mode_choice: None,
        effects,
        duration,
    }
}

#[cfg(test)]
pub(crate) mod tests;
