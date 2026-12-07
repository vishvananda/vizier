//! Rendering for source-controller card-draw destruction triggers.

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerControllerScope, TriggerEventKind,
    TriggerSubject,
};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "draw destruction trigger definition",
        ))?;
    if trigger.event != TriggerEventKind::DrawCard
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.object_filter.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source draw destruction trigger",
        ));
    }
    if !ProgramDecoder::new(super::trigger_dynamic_render::resolution_program(
        catalog, ability,
    )?)?
    .destroy_target()?
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "regenerable source destruction",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("When you draw a card, destroy ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}
