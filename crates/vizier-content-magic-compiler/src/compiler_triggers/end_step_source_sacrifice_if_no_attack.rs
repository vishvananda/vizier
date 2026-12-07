use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerConditionSpec, TriggerControllerScope,
    TriggerStep,
};

pub(crate) fn sacrifice_if_no_attack() -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::End,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.intervening_condition =
        Some(TriggerConditionSpec::SourceControllerDidNotAttackThisTurn);
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
        ),
        "trigger.end_step_source_controller_did_not_attack_sacrifice",
        "trigger.end_step_source_controller_did_not_attack_sacrifice",
    )
}
