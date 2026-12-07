use crate::{AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerStep};

pub(crate) fn sacrifice_and_create_token(
    token: EffectSpec,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.subject = crate::TriggerSubject::AttachedObject;
    (
        crate::ability_spec::trigger_ast(trigger, vec![EffectSpec::SacrificeBoundObject, token]),
        "trigger.attached_upkeep_sacrifice_and_token",
        "trigger.attached_upkeep_sacrifice_and_create_token",
    )
}

#[cfg(test)]
#[path = "attached_upkeep_sacrifice_token_tests.rs"]
pub(crate) mod tests;
