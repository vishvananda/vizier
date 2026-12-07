//! Casting an instant or sorcery pumps the source, using the ordinary trigger
//! and continuous-effect owners. Copying a spell is a distinct event.
use crate::{AbilityAst, EffectDuration, TargetSpecPredicate, TriggerControllerScope};

pub(crate) fn source_pump(effect: crate::EffectSpec) -> (AbilityAst, &'static str, &'static str) {
    (
        until_end_of_turn(
            TargetSpecPredicate::SpellCardTypes(vec!["Instant".to_owned(), "Sorcery".to_owned()]),
            TriggerControllerScope::SourceController,
            effect,
        ),
        "trigger.cast_instant_sorcery_source_pump",
        "trigger.cast_instant_sorcery_source_pump",
    )
}

pub(crate) fn until_end_of_turn(
    filter: TargetSpecPredicate,
    scope: TriggerControllerScope,
    effect: crate::EffectSpec,
) -> AbilityAst {
    let mut ability = super::spell_cast::spell_cast_trigger_ast(filter, scope, None, effect);
    if let AbilityAst::TriggeredEffects { duration, .. } = &mut ability {
        *duration = Some(EffectDuration::UntilEndOfTurn);
    }
    ability
}

#[cfg(test)]
pub(crate) mod tests;
