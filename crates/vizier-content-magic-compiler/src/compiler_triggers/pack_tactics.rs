//! CR 207.2c: the label has no rules meaning; the printed historical condition does.
use crate::{AbilityAst, EffectDuration, EffectSpec, TriggerObservationCondition};

pub(crate) fn trigger(
    threshold: i64,
    targets: Vec<crate::TargetSpec>,
    effects: Vec<EffectSpec>,
    duration: Option<EffectDuration>,
    labelled: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::Any,
        crate::SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::AttackersDeclared;
    trigger.step = None;
    trigger.subject = crate::TriggerSubject::Source;
    // Once true this historical intervening-if cannot become false: changing
    // power or removing attackers later does not change what was declared.
    trigger.observation_condition =
        Some(TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(threshold));
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets,
            mode_choice: None,
            effects,
            duration,
        },
        "trigger.source_attacks_total_power",
        if labelled {
            "trigger.pack_tactics"
        } else {
            "trigger.source_attacks_total_power"
        },
    )
}

#[cfg(test)]
pub(crate) mod tests;
