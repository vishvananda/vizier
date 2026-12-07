//! Radiance is an ability word; the color-relative recipient expansion owns its rule.
use crate::{AbilityAst, AbilitySpec, EffectSpec, SpellEffectSpec, TargetSpecPredicate};
use vizier_rules::Program;

pub(crate) fn wrap(
    mut spell: SpellEffectSpec,
    labelled: bool,
    mechanic: &'static str,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mechanic = match (labelled, mechanic) {
        (true, "zone.destroy") => "radiance.destroy",
        (false, "zone.destroy") => "shared_color.destroy",
        (true, "damage.targeted_numeric") => "radiance.damage",
        (false, "damage.targeted_numeric") => "shared_color.damage",
        (true, "modify.power_toughness_eot") => "radiance.pump",
        (false, "modify.power_toughness_eot") => "shared_color.pump",
        (true, "continuous.grant_keyword_until_end_of_turn") => "radiance.keyword",
        (false, "continuous.grant_keyword_until_end_of_turn") => "shared_color.keyword",
        _ => return None,
    };
    spell.effects = vec![EffectSpec::Radiance {
        effects: spell.effects,
    }];
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.shared_color",
        mechanic,
    ))
}

pub(super) fn ordinary(spec: &AbilitySpec) -> Option<AbilitySpec> {
    let [EffectSpec::Radiance { effects }] = spec.effects.as_slice() else {
        return None;
    };
    let mut ordinary = spec.clone();
    ordinary.effects.clone_from(effects);
    Some(ordinary)
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let ordinary = ordinary(spec)?;
    let [target] = ordinary.targets.as_slice() else {
        return None;
    };
    let TargetSpecPredicate::PermanentTypes(types) = &target.predicate else {
        return None;
    };
    let program = crate::compiler::lower_spec(&ordinary);
    let maximum = std::cell::Cell::new(0_u16);
    let mut scan = program.operations.clone();
    crate::compiler_program_remap::operations(
        &mut scan,
        &|r| {
            maximum.set(maximum.get().max(r.index));
            r
        },
        0,
    );
    for r in &program.parameters {
        maximum.set(maximum.get().max(r.index));
    }
    let mask = types.iter().fold(0_u8, |mask, ty| mask | ty.runtime_bit());
    vizier_content_magic::radiance_program::expand(program, mask, maximum.get().checked_add(1)?)
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Radiance { effects } = effect else {
        return false;
    };
    hash.bytes(b"effect.radiance-v1");
    hash.u64(effects.len().try_into().expect("bounded effects"));
    for effect in effects {
        crate::hash::hash_effect_spec(hash, effect);
    }
    true
}

#[cfg(test)]
#[path = "compiler_radiance_tests.rs"]
pub(crate) mod tests;
