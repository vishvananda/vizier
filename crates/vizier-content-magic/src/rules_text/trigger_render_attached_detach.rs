use crate::{
    AbilitySource, AbilityZone, DefinitionCatalog, TriggerDefinition, TriggerEventKind,
    TriggerSubject,
};
use vizier_rules::{ActionKind, ProgramKind};

use super::super::fragments::{TokenBuilder, attached_subject};
use super::super::token::RulesTextErrorKind;
use super::{ProgramDecoder, SimpleTriggerContext};

pub(super) fn append(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    trigger: &TriggerDefinition,
    context: SimpleTriggerContext,
    decoder: &ProgramDecoder<'_>,
) -> Result<bool, RulesTextErrorKind> {
    if context != SimpleTriggerContext::SourceEnters
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.object_filter.is_some()
        || decoder.program.kind != ProgramKind::TriggerResolution
    {
        return Ok(false);
    }
    let Ok(inputs) = decoder.unique_action(ActionKind::DetachAttachedObject) else {
        return Ok(false);
    };
    if !inputs.is_empty() || !decoder.program.parameters.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-entry attached Equipment detach action",
        ));
    }
    output.text(", unattach ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(".");
    Ok(true)
}
