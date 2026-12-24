//! Paradox labels ordinary origin-filtered casts and quantities (CR 207.2c).
use crate::{AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec};
use vizier_rules::{Program, ProgramKind};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let kind = if spec.kind == crate::AbilityKind::Triggered {
        ProgramKind::TriggerResolution
    } else {
        ProgramKind::Resolution
    };
    match spec.effects.as_slice() {
        [
            EffectSpec::Primitive(EffectPrimitive::Draw {
                count,
                recipient: EffectRecipient::AbilityController,
            }),
        ] if count == &vizier_content_magic::paradox_program::count() => {
            Some(vizier_content_magic::paradox_program::draw(kind))
        }
        [
            EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                counter: Some(counter),
                amount: crate::CounterChangeAmount::SourceCount,
                recipient: EffectRecipient::Source,
                optional: false,
            }),
        ] => Some(vizier_content_magic::paradox_program::double_source_counters(*counter, kind)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "compiler_paradox_tests.rs"]
pub(crate) mod tests;
