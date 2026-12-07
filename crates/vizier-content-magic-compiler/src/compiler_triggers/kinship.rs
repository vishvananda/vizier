//! Kinship is an ability word; the printed conditional procedure owns its effects.
use crate::{AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerStep};

pub(crate) fn lower(
    effects: Vec<EffectSpec>,
    span: Option<crate::EffectDuration>,
) -> (AbilityAst, &'static str, &'static str) {
    let trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    let mut ast = crate::ability_spec::trigger_ast(trigger, vec![EffectSpec::Kinship { effects }]);
    if let AbilityAst::TriggeredEffects { duration, .. } = &mut ast {
        *duration = span;
    }
    (ast, "trigger.kinship", "trigger.kinship")
}
