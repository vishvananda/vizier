//! Destruction grammar shared by spell and activated-ability clauses.
//!
//! One target parser and one "destroy all" parser recognize every destruction
//! shape; spell and activated callers differ only in the contract tags they
//! attach and in which target shapes they admit.

use crate::{EffectRecipient, EffectSpec, NumberExpr};

#[path = "compiler_destruction_optional.rs"]
pub(crate) mod optional;
#[path = "compiler_destruction_power.rs"]
mod power;
#[path = "compiler_destruction_surveil.rs"]
mod surveil;

pub(super) fn lower_effects(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    if let [
        EffectSpec::DestroyObject {
            recipient: EffectRecipient::AnnouncedTargets,
            regeneration_allowed,
        },
    ] = spec.effects.as_slice()
    {
        let maximum = u16::try_from(spec.targets.len()).ok()?;
        if spec.kind != crate::AbilityKind::Spell
            || !(2..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(&maximum)
            || spec.targets.iter().any(|target| target.maximum != 1)
        {
            return None;
        }
        return Some(crate::compiler_effects::announced_target_destruction(
            maximum,
            *regeneration_allowed,
        ));
    }
    if let Some(program) = surveil::lower_effects(spec) {
        return Some(program);
    }
    if let Some(program) = optional::lower(spec) {
        return Some(program);
    }
    if spec.kind == crate::AbilityKind::Spell
        && spec.targets.len() == 1
        && matches!(
            spec.effects.as_slice(),
            [
                EffectSpec::DestroyObject { recipient: EffectRecipient::Target, .. },
                EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                    amount: NumberExpr::Constant(amount),
                    recipient: EffectRecipient::AbilityController,
                }),
            ] if *amount > 0
        )
    {
        return crate::compiler_program_sequence::sequence_effects(spec);
    }
    let target_count = u32::try_from(spec.targets.len()).ok()?;
    if spec.kind != crate::AbilityKind::Spell
        || !(2..=u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&target_count)
        || spec.effects.len() != spec.targets.len()
        || spec
            .targets
            .iter()
            .any(|target| target.minimum != 1 || target.maximum != 1 || !target.distinct)
    {
        return None;
    }
    let mut regeneration = None;
    for effect in &spec.effects {
        let EffectSpec::DestroyObject {
            recipient: EffectRecipient::Target,
            regeneration_allowed,
        } = effect
        else {
            return None;
        };
        if regeneration.is_some_and(|shared| shared != *regeneration_allowed) {
            return None;
        }
        regeneration = Some(*regeneration_allowed);
    }
    Some(crate::compiler_effects::multi_targeted_destruction(
        target_count,
        regeneration?,
    ))
}

#[cfg(test)]
#[path = "compiler_destruction_creature_or_planeswalker_tests.rs"]
mod creature_or_planeswalker_tests;

#[cfg(test)]
#[path = "compiler_destruction_creature_tests.rs"]
mod creature_tests;

#[cfg(test)]
#[path = "compiler_destruction_tapped_tests.rs"]
mod tapped_tests;

#[cfg(test)]
#[path = "compiler_destruction_tests.rs"]
mod tests;
