//! Spell and source-entry lowering for public library piles.
use crate::{AbilityAst, AbilityKind, AbilitySpec, EffectSpec, LibraryTopAction};
use vizier_rules::{Program, ProgramKind};

pub(crate) fn ability(
    count: u16,
    opponent_separates: bool,
    source_entry: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let effects = vec![EffectSpec::LibraryTop(
        LibraryTopAction::PublicLibraryPiles {
            count,
            opponent_separates,
        },
    )];
    let ast = if source_entry {
        crate::compiler_triggers::source_entry_trigger_ast(None, None, effects)
    } else {
        crate::ability_spec::spell_effects(Vec::new(), effects, None)
    };
    (ast, "library.public_piles", "library.public_piles")
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::LibraryTop(LibraryTopAction::PublicLibraryPiles {
            count,
            opponent_separates,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !spec.targets.is_empty()
        || !(1..=vizier_rules::library_pile_action::MAX_CARDS).contains(count)
    {
        return None;
    }
    let kind = match spec.kind {
        AbilityKind::Spell => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Activated | AbilityKind::Static => return None,
    };
    Some(vizier_content_magic::public_library_piles::program(
        kind,
        *count,
        *opponent_separates,
    ))
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::LibraryTop(LibraryTopAction::PublicLibraryPiles {
        count,
        opponent_separates,
    }) = effect
    else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::objects::EFFECT_PUBLIC_LIBRARY_PILES,
    );
    hash.u32(u32::from(*count));
    hash.bool(*opponent_separates);
    true
}
