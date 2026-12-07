//! Decode monarchy from the typed trigger and action rather than Oracle text.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source entry monarch");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || *program != crate::monarch_program::acquire(vizier_rules::ProgramKind::TriggerResolution)
    {
        return Err(invalid());
    }
    let mut tokens = vec![RulesTextToken::Text("When ".into())];
    tokens.extend(super::fragments::object_subject(catalog, face, false));
    tokens.push(RulesTextToken::Text(
        " enters, you become the monarch.".into(),
    ));
    Ok(tokens)
}
