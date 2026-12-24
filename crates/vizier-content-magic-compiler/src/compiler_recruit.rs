//! CR 701.70: one typed keyword action, independent of its printed host.
use crate::{AbilityKind, EffectSpec};
use vizier_rules::{Program, ProgramKind};

pub(super) fn lower(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Recruit { .. } = effect else {
        return None;
    };
    vizier_content_magic::recruit_program(match kind {
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Static => return None,
    })
}

#[cfg(test)]
#[path = "compiler_recruit_tests.rs"]
pub(crate) mod tests;
