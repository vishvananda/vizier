//! Decode cascade from the typed cast trigger and procedure, never source text.
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TriggerEventKind,
    TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProgramKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("cascade source-cast trigger and action");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::SpellCast
        || trigger.subject != TriggerSubject::Source
        || ability.active_zones.zones != [AbilityZone::Stack]
        || !ability.targets.is_empty()
        || program.kind != ProgramKind::TriggerResolution
        || !program.parameters.is_empty()
        || !matches!(program.operations.as_slice(), [Operation::ApplyAction {
            kind: ActionKind::Cascade, inputs, .. }, Operation::Return] if inputs.is_empty())
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("Cascade");
    Ok(output.finish())
}

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ability_ids: &[crate::AbilityDefId],
) -> Result<Option<super::token::RulesTextBlock>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    let mut owner = None;
    for (index, id) in ability_ids.iter().enumerate() {
        let ability = catalog
            .ability(*id)
            .ok_or(RulesTextErrorKind::MissingAbility)?;
        if catalog
            .registries
            .mechanics
            .get(ability.mechanic)
            .is_none_or(|entry| entry.external_id != "casting.cascade")
        {
            return Ok(None);
        }
        if owner.is_some_and(|owner| owner != ability.owner) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "cascade group owner",
            ));
        }
        owner = Some(ability.owner);
        let face =
            AbilitySource::new(catalog, ability.owner).ok_or(RulesTextErrorKind::MissingFace)?;
        render(catalog, face, ability)?;
        output.text(if index == 0 { "Cascade" } else { ", cascade" });
    }
    Ok(Some(super::token::RulesTextBlock {
        source: super::token::RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
        tokens: output.finish(),
    }))
}
