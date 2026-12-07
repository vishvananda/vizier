//! A regeneration prohibition is independent of an exile-on-death replacement.
use super::{AbilitySpec, EffectSpec, Program, captured_regeneration_prohibition_contribution};

pub(super) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    match spec.effects.as_slice() {
        [
            EffectSpec::CreateDyingCreatureExileReplacement { .. },
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { .. }),
            EffectSpec::CantBeRegeneratedUntilEndOfTurn,
        ]
        | [EffectSpec::CantBeRegeneratedUntilEndOfTurn] => {
            Some(vec![captured_regeneration_prohibition_contribution()])
        }
        _ => None,
    }
}
