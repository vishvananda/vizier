//! Blight is a keyword action (CR 701.68), including an additional activation cost.
#[path = "compiler_blight_lowering.rs"]
mod lowering;
pub(super) use lowering::{lower_composed, lower_effect};

pub(crate) fn step_trigger(
    step: crate::TriggerStep,
    scope: crate::TriggerControllerScope,
    effects: Vec<crate::EffectSpec>,
) -> (crate::AbilityAst, &'static str, &'static str) {
    let trigger =
        crate::ability_spec::step_trigger_spec(step, scope, crate::SourceTapCondition::Any);
    (
        crate::ability_spec::trigger_ast(trigger, effects),
        "trigger.step_controlled_creature_counter_placement",
        "counter.controlled_creature_minus_one",
    )
}
