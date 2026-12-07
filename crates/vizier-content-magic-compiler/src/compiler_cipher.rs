//! Cipher's printed keyword appends its encoding instruction to the spell.

use crate::{AbilityAst, AbilityKind, AbilitySpec, EffectSpec};
use vizier_rules::Program;

pub(crate) fn append(
    (primary, syntax, mechanic): (AbilityAst, &'static str, &'static str),
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(mut spell) = primary else {
        return None;
    };
    spell.effects.push(EffectSpec::CipherEncode);
    let ast = AbilityAst::SpellEffects(spell);
    lower_composed(&AbilitySpec::from_ast(&ast))?;
    Some((ast, syntax, mechanic))
}

pub(super) fn lower_composed(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Spell
        || spec.effects.len() < 2
        || !matches!(spec.effects.last(), Some(EffectSpec::CipherEncode))
    {
        return None;
    }
    let mut primary = spec.clone();
    primary.effects.pop();
    let program = crate::compiler::lower_one_effect_spec(&primary)?;
    vizier_content_magic::cipher_program::append_encoding(program)
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    match effect {
        EffectSpec::CipherEncode => Some(vizier_content_magic::cipher_program::encoding_program()),
        EffectSpec::CipherCastCopy => {
            Some(vizier_content_magic::cipher_program::cast_copy_program())
        }
        _ => None,
    }
}

pub(super) fn granted_trigger() -> AbilityAst {
    crate::compiler_triggers::damage_trigger_ast(
        crate::TriggerSubject::SourceCombatDamage,
        Some(crate::TargetSpecPredicate::Player),
        EffectSpec::CipherCastCopy,
    )
}

pub(super) fn remove_lowered_keyword(
    card: &mut crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
) {
    if abilities
        .iter()
        .any(|ability| ability.spec.effects.contains(&EffectSpec::CipherEncode))
    {
        card.keywords
            .retain(|keyword| !keyword.eq_ignore_ascii_case("Cipher"));
    }
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let tag = match effect {
        EffectSpec::CipherEncode => crate::semantic_tag::procedures::EFFECT_CIPHER_ENCODE,
        EffectSpec::CipherCastCopy => crate::semantic_tag::procedures::EFFECT_CIPHER_CAST_COPY,
        _ => return false,
    };
    crate::semantic_tag::hash_extended_tag(hash, tag);
    true
}

#[cfg(test)]
#[path = "compiler_cipher_tests.rs"]
pub(crate) mod tests;
