//! Repartee labels an ordinary cast trigger, qualified by its announced targets.
use crate::{
    AbilityAst, EffectDuration, EffectSpec, TargetSpec, TargetSpecPredicate,
    TriggerControllerScope, TriggerObservationCondition,
};

pub(crate) fn trigger(
    types: Vec<crate::PermanentType>,
    targets: Vec<TargetSpec>,
    effects: Vec<EffectSpec>,
    duration: Option<EffectDuration>,
    labelled: bool,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::TriggeredEffects { mut trigger, .. } =
        super::spell_cast::spell_cast_trigger_ast(
            TargetSpecPredicate::SpellCardTypes(vec!["Instant".to_owned(), "Sorcery".to_owned()]),
            TriggerControllerScope::SourceController,
            None,
            effects.first()?.clone(),
        )
    else {
        unreachable!("cast constructor produces a typed trigger")
    };
    trigger.observation_condition = Some(TriggerObservationCondition::SpellTargetsPermanentTypes(
        types,
    ));
    Some((
        AbilityAst::TriggeredEffects {
            trigger,
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets,
            mode_choice: None,
            effects,
            duration,
        },
        "trigger.cast_targeting_permanent",
        if labelled {
            "trigger.repartee"
        } else {
            "trigger.cast_targeting_permanent"
        },
    ))
}

#[cfg(test)]
pub(crate) mod tests;
