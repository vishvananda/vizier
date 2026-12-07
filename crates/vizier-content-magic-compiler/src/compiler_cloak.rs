//! Cloak supplies a distinct Magic face-down profile to the manifest procedure.
#[path = "compiler_cloak_inspection.rs"]
mod inspection;
#[cfg(feature = "oracle-grammar")]
pub(crate) use inspection::inspected_library_top;
#[path = "compiler_cloak_lower.rs"]
mod lower;
#[path = "compiler_cloak_pile.rs"]
mod pile;
use crate::ability_spec::{ManifestSource, activated_effects, spell_effects};
use crate::{AbilityAst, AbilitySpec, EffectSpec};
pub(crate) use pile::target_and_library;
#[cfg(feature = "oracle-grammar")]
pub(super) use pile::{disguise_subset, disguise_subset_effect, force_face_up};
use vizier_rules::Program;

pub(super) fn cloak_spell(
    source: ManifestSource,
    count: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::Cloak(crate::ability_spec::CloakSpec::Cards {
                source,
                count,
            })],
            None,
        ),
        "spell.cloak",
        "cloak",
    )
}

pub(super) fn cloak_activated(
    activation: crate::ActivationSpec,
    source: ManifestSource,
    count: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::Cloak(crate::ability_spec::CloakSpec::Cards {
                source,
                count,
            })],
            None,
        ),
        "activated.cloak",
        "cloak",
    )
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    lower::lower(spec)
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if pile::hash_effect(hash, effect) {
        return true;
    }
    if inspection::hash_effect(hash, effect) {
        return true;
    }
    let EffectSpec::Cloak(crate::ability_spec::CloakSpec::Cards { source, count }) = effect else {
        return false;
    };
    hash.bytes(b"effect.cloak.v1");
    hash.tag(match source {
        ManifestSource::LibraryTop => 0,
        ManifestSource::Hand => 1,
        ManifestSource::Dread => 2,
    });
    hash.u32(u32::from(*count));
    true
}

#[cfg(test)]
#[path = "compiler_cloak_tests.rs"]
pub(crate) mod tests;

/// A modal instruction can use the profile even when the enclosing mechanic
/// identifies the mode header rather than its inner effect.
pub(super) fn requires_profile(ast: &AbilityAst) -> bool {
    let spec = AbilitySpec::from_ast(ast);
    let mut required = false;
    for effect in spec.effects.iter().chain(
        spec.mode_choice
            .iter()
            .flat_map(|choice| choice.modes.iter().flat_map(|mode| &mode.effects)),
    ) {
        crate::effect_structure::walk_effects(effect, &mut |effect| {
            required |= matches!(effect, EffectSpec::Cloak(_));
        });
    }
    required
}
