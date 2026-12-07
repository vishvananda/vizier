//! Numeric static allowances for land plays on the controller's turns.
use crate::EffectSpec;
use vizier_rules::{Program, RestrictionKind};

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::LandPlayAllowance { additional } = effect else {
        return None;
    };
    (*additional > 0).then(|| {
        crate::compiler_effects::constant_restriction_program(
            vec![i64::from(*additional)],
            RestrictionKind::AdditionalLandPlays,
        )
    })
}

#[cfg(test)]
#[path = "compiler_static_land_play_tests.rs"]
pub(crate) mod tests;
