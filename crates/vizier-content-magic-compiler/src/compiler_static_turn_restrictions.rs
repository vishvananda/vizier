//! Global static turn and land restrictions.

use crate::EffectSpec;
use vizier_rules::{Program, RestrictionKind};

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let kind = match effect {
        EffectSpec::ForbidLandPlaying => RestrictionKind::PlayersCantPlayLands,
        EffectSpec::ForbidLandBattlefieldEntry => RestrictionKind::LandsCantEnterBattlefield,
        _ => return None,
    };
    Some(crate::compiler_effects::constant_restriction_program(
        Vec::new(),
        kind,
    ))
}
