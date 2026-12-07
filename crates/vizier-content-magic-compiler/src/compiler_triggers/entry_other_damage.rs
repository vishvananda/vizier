//! Source-entry damage reuses the shared damage effect and simultaneous proposals.
use crate::{AbilityKind, EffectRecipient, EffectSpec, PermanentType};
use vizier_rules::{Program, ProgramKind};

pub(crate) fn lower(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
        kind: (),
        amount,
        recipient: EffectRecipient::OtherCreatures,
    }) = effect
    else {
        return None;
    };
    let mut program = crate::compiler_numeric::selected_mass_damage(
        amount,
        &crate::MassDamageSelector {
            permanent_types: vec![PermanentType::Creature],
            required_subtypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            keyword: None,
            attacking: false,
            players: false,
        },
        true,
    );
    if kind == AbilityKind::Triggered {
        program.kind = ProgramKind::TriggerResolution;
    }
    Some(program)
}

#[cfg(test)]
pub(crate) mod tests;
