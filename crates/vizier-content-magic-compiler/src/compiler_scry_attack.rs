//! Attack triggers that compose the source selector with a library effect.
use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEventKind,
    TriggerSubject,
};

pub(crate) fn attack_scry(count: u16) -> (AbilityAst, &'static str, &'static str) {
    let form = "trigger.source_attacks_scry";
    (source_attack(super::scry_effect(count)), form, form)
}

pub(crate) fn source_attack(effect: EffectSpec) -> AbilityAst {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.event = TriggerEventKind::AttackersDeclared;
    trigger.step = None;
    trigger.subject = TriggerSubject::Source;
    crate::ability_spec::trigger_ast(trigger, vec![effect])
}
