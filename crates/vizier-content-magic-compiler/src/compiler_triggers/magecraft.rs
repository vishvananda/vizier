//! Magecraft is an ability word; the cast-or-copy clause supplies its meaning.
use crate::{AbilityAst, TargetSpecPredicate, TriggerEventKind};

pub(crate) fn trigger(
    effects: Vec<crate::EffectSpec>,
    duration: Option<crate::EffectDuration>,
    labelled: bool,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::TriggeredEffects { mut trigger, .. } =
        super::spell_cast::spell_cast_trigger_ast(
            TargetSpecPredicate::SpellCardTypes(vec!["Instant".to_owned(), "Sorcery".to_owned()]),
            crate::TriggerControllerScope::SourceController,
            None,
            effects.first()?.clone(),
        )
    else {
        unreachable!("spell cast constructor produces a typed trigger")
    };
    trigger.additional_events = vec![TriggerEventKind::SpellCopied];
    Some((
        AbilityAst::TriggeredEffects {
            trigger,
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects,
            duration,
        },
        "trigger.cast_or_copy_instant_sorcery",
        if labelled {
            "trigger.magecraft"
        } else {
            "trigger.cast_or_copy_instant_sorcery"
        },
    ))
}

#[cfg(test)]
pub(crate) mod tests;
