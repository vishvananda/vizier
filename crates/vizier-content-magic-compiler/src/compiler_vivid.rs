//! Vivid is an ability word; only the following instruction has rules meaning.
use crate::{EffectRecipient, EffectSpec, NumberExpr, NumberQuery};
use vizier_rules::Program;

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    match effect {
        EffectSpec::ControlledColorsMana => Some(vizier_content_magic::vivid::mana()),
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Extension(NumberQuery::ControlledPermanentColorCount),
            recipient: EffectRecipient::AbilityController,
        }) => Some(vizier_content_magic::vivid::draw()),
        _ => None,
    }
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::ControlledColorsMana => hash.bytes(b"mana.controlled-permanent-colors-v1"),
        _ => return false,
    }
    true
}

#[cfg(test)]
#[path = "compiler_vivid_tests.rs"]
pub(crate) mod tests;
