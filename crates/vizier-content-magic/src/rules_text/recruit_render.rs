//! Source-blind rendering of the canonical Recruit action.
use super::fragments::{TokenBuilder, ability_activation_prefix, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("recruit");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(|| invalid.clone())?;
    if crate::recruit_program(program.kind).as_ref() != Some(program)
        || ability.token_definitions.len() != 1
    {
        return Err(invalid);
    }
    let mut out = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Spell => out.text("Recruit."),
        AbilityKind::Activated => {
            out.extend(ability_activation_prefix(catalog, face, ability)?);
            out.text("Recruit.");
        }
        AbilityKind::Triggered => {
            let trigger = ability.trigger.as_ref().ok_or_else(|| invalid.clone())?;
            match (trigger.event, trigger.subject, trigger.controller_scope) {
                (TriggerEventKind::ZoneChange, TriggerSubject::Source, _) => {
                    out.text("When ");
                    out.extend(object_subject(catalog, face, false));
                    if trigger.to_zone == Some(AbilityZone::Battlefield) {
                        out.text(" enters, recruit.");
                    } else if trigger.from_zone == Some(AbilityZone::Battlefield)
                        && trigger.to_zone == Some(AbilityZone::Graveyard)
                    {
                        out.text(" dies, recruit.");
                    } else {
                        return Err(invalid);
                    }
                }
                (
                    TriggerEventKind::AttackersDeclared,
                    TriggerSubject::Any,
                    TriggerControllerScope::SourceController,
                ) => out.text("Whenever you attack, recruit."),
                _ => return Err(invalid),
            }
        }
        AbilityKind::Static => return Err(invalid),
    }
    Ok(out.finish())
}
