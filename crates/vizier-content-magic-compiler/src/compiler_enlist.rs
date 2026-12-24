//! Enlist is a combat permission paired with its reflexive power trigger.
use crate::{AbilityKind, AbilitySpec, EffectSpec};

pub(super) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    (spec.kind == AbilityKind::Triggered && spec.effects == [EffectSpec::Enlist])
        .then(vizier_content_magic::enlist_resolution)
}

#[cfg(test)]
#[path = "compiler_enlist_tests.rs"]
pub(crate) mod tests;
