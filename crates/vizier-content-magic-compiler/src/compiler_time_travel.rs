//! Lower Magic's time travel keyword action into its resolution program.
use crate::{AbilityKind, EffectSpec};
use vizier_rules::{Program, ProgramKind};

pub(super) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::TimeTravel { times } = effect else {
        return None;
    };
    Some(vizier_content_magic::time_travel::program(
        *times,
        match kind {
            AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Static => return None,
        },
    ))
}

#[cfg(test)]
#[path = "compiler_time_travel_tests.rs"]
pub(crate) mod tests;
