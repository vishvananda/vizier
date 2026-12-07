#[path = "trigger_attached_attack_damage_render.rs"]
mod attack;
#[path = "trigger_attached_damage_capture_render.rs"]
mod capture;

use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn supports(mechanic: &str) -> bool {
    matches!(
        mechanic,
        "trigger.attached_attack_damage_target"
            | "trigger.attached_damage_received_life_gain"
            | "trigger.attached_damage_subject_controller_damage"
            | "trigger.attached_damage_reflection"
    )
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    match catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .map(|mechanic| mechanic.external_id.as_str())
    {
        Some("trigger.attached_attack_damage_target") => attack::render(catalog, face, ability),
        Some(
            "trigger.attached_damage_received_life_gain"
            | "trigger.attached_damage_subject_controller_damage"
            | "trigger.attached_damage_reflection",
        ) => capture::render(catalog, face, ability),
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "attached damage mechanic",
        )),
    }
}
