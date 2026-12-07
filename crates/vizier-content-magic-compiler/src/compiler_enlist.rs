//! Enlist is a combat permission paired with its reflexive power trigger.
use crate::{AbilityAst, AbilityKind, AbilitySpec, EffectSpec};

pub(super) fn enlist() -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::Any,
        crate::SourceTapCondition::Any,
    );
    trigger.step = None;
    trigger.event = crate::TriggerEventKind::EnlistedAsAttacker;
    trigger.subject = crate::TriggerSubject::Source;
    (
        crate::ability_spec::trigger_ast(trigger, vec![EffectSpec::Enlist]),
        "keyword.enlist",
        "keyword.enlist",
    )
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    (spec.kind == AbilityKind::Triggered && spec.effects == [EffectSpec::Enlist])
        .then(vizier_content_magic::enlist_resolution)
}

#[cfg(test)]
#[path = "compiler_enlist_tests.rs"]
pub(crate) mod tests;
