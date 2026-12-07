//! Compile the same public coordinated draw procedure for spells and triggers.
use crate::{AbilityAst, AbilityKind, AbilitySpec, EffectSpec};
use vizier_content_magic::bounded_player_draws::Terms;
use vizier_rules::{Program, ProgramKind};

pub(crate) fn ability(terms: Terms, entry: bool) -> (AbilityAst, &'static str, &'static str) {
    let effect = EffectSpec::BoundedPlayerDraws(terms);
    let ast = if entry {
        crate::compiler_triggers::source_zone_change_effect_ast(
            None,
            Some(crate::AbilityZone::Battlefield),
            effect,
        )
    } else {
        crate::ability_spec::spell_effects(Vec::new(), vec![effect], None)
    };
    (ast, "draw.bounded_players", "draw.bounded_players")
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::BoundedPlayerDraws(terms)] = spec.effects.as_slice() else {
        return None;
    };
    if !spec.targets.is_empty() || !terms.valid() {
        return None;
    }
    let kind = match spec.kind {
        AbilityKind::Spell => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Activated | AbilityKind::Static => return None,
    };
    Some(vizier_content_magic::bounded_player_draws::program(
        kind, *terms,
    ))
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::BoundedPlayerDraws(terms) = effect else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::procedures::EFFECT_BOUNDED_PLAYER_DRAWS,
    );
    hash.u32(u32::from(terms.maximum));
    hash.bool(terms.other_players_only);
    hash.u32(u32::from(terms.life_per_undrawn_card));
    true
}
