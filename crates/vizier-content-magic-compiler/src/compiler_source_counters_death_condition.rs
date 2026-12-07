use crate::{
    AbilityAst, EffectCondition, EffectSpec, ResolutionNumberExpression, TriggerConditionSpec,
};

pub(super) fn any_creature_died(
    scope: crate::TriggerControllerScope,
    counter: crate::CounterKind,
    morbid: bool,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut ast = crate::ability_spec::step_trigger_ast(
        crate::TriggerStep::End,
        scope,
        crate::SourceTapCondition::Any,
        EffectSpec::ChangeSourceCounters {
            counter,
            amount: ResolutionNumberExpression::Constant(1),
            maximum: None,
        },
    );
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.intervening_condition = Some(TriggerConditionSpec::All(vec![
        EffectCondition::CreaturesDiedThisTurn,
    ]));
    Some((
        ast,
        "trigger.end_step_if_creature_died_add_source_counter",
        if morbid {
            "morbid.trigger"
        } else {
            "trigger.death_history_source_counter_if_any"
        },
    ))
}
