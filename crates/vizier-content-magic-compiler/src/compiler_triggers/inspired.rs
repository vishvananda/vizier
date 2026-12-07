//! Inspired is an ability word. Its source's actual untap transition owns the rule.
use crate::{AbilityAst, TriggerControllerScope, TriggerEventKind};

pub(crate) fn trigger(
    targets: Vec<crate::TargetSpec>,
    effects: Vec<crate::EffectSpec>,
    duration: Option<crate::EffectDuration>,
    labelled: bool,
    only_once_each_turn: bool,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut ast = super::source_entry_trigger_ast(None, None, effects);
    let AbilityAst::TriggeredEffects {
        trigger,
        targets: slots,
        duration: span,
        ..
    } = &mut ast
    else {
        return None;
    };
    trigger.event = TriggerEventKind::BecomesUntapped;
    trigger.to_zone = None;
    trigger.controller_scope = TriggerControllerScope::SourceController;
    if only_once_each_turn {
        trigger.observation_condition =
            Some(crate::ability_spec::TriggerObservationCondition::OnlyOnceEachTurn);
    }
    *slots = targets;
    *span = duration;
    Some((
        ast,
        "trigger.source_becomes_untapped",
        if labelled {
            "trigger.inspired"
        } else {
            "trigger.source_becomes_untapped"
        },
    ))
}

#[cfg(test)]
pub(crate) mod tests;
