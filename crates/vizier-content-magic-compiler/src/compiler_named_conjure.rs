//! Whole-trigger lowering for the public fixed-name Conjure action.

use crate::{AbilityKind, AbilitySpec, EffectSpec};

pub(super) fn name(spec: &AbilitySpec) -> Option<&str> {
    let [EffectSpec::ConjureNamedCard { name }] = spec.effects.as_slice() else {
        return None;
    };
    Some(name)
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    (name(spec).is_some() && spec.kind == AbilityKind::Triggered && spec.targets.is_empty())
        .then(vizier_content_magic::named_conjure::trigger_program)
}
