//! Lower Magic's time travel keyword action into its resolution program.
use crate::{AbilityAst, AbilityKind, EffectSpec};
use vizier_rules::{Program, ProgramKind};

pub(crate) fn spell(times: u16) -> Option<(AbilityAst, &'static str, &'static str)> {
    (times > 0 && times <= u16::MAX / 4).then(|| {
        (
            crate::ability_spec::spell_effects(
                vec![],
                vec![EffectSpec::TimeTravel { times }],
                None,
            ),
            "spell.time_travel",
            "counter.time_travel",
        )
    })
}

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
