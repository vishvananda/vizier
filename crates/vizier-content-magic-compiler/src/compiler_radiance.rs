//! Radiance is an ability word; the color-relative recipient expansion owns its rule.
use crate::{AbilitySpec, EffectSpec, TargetSpecPredicate};
use vizier_rules::Program;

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
