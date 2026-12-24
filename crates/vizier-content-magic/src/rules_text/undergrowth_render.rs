//! Reconstruct printed undergrowth clauses from the fully checked count dataflow.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::graveyard_count_program;
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("graveyard count clause");
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .map(|entry| entry.external_id.as_str())
        .ok_or_else(invalid)?;
    let mut tokens = if mechanic == "undergrowth.life" {
        super::trigger_render::render_source_life_change_trigger(catalog, face, ability)?
    } else {
        let program = super::misc_render::resolution_program(catalog, ability)?;
        let card_type = graveyard_count_program::decode(program).ok_or_else(invalid)?;
        let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
        if trigger.event != crate::TriggerEventKind::ZoneChange
            || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
            || trigger.subject != crate::TriggerSubject::Source
            || trigger.from_zone.is_some()
        {
            return Err(invalid());
        }
        vec![RulesTextToken::Text(format!(
            "When this creature enters, it deals 1 damage to target opponent for each {} card in your graveyard.",
            card_type.oracle_name().to_ascii_lowercase()
        ))]
    };
    if mechanic.starts_with("undergrowth.") {
        tokens.insert(0, RulesTextToken::Text("Undergrowth — ".into()));
    }
    Ok(tokens)
}
