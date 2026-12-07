use vizier_rules::{ActionKind, ProgramKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerControllerScope, TriggerEventKind,
    TriggerStep,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{TokenBuilder, object_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "upkeep linked-return trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Any
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep source-sacrifice linked-return trigger",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "upkeep source-sacrifice linked-return program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [source, mode] = decoder.unique_action(ActionKind::ManageLinkedExile)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional source-sacrifice action",
        ));
    };
    if program.kind != ProgramKind::TriggerResolution
        || program.parameters.as_slice() != [*source]
        || source.value_type != ValueType::Target
        || vizier_rules::LinkedExileProcedureKind::from_operand(decoder.integer(*mode)?)
            != Some(vizier_rules::LinkedExileProcedureKind::SacrificeSourceAndReturn)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional source-sacrifice target",
        ));
    }
    decoder.require_validated_target(*source)?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, you may sacrifice ");
    output.extend(object_subject(catalog, face, false));
    output.text(". If you do, return each card exiled with ");
    output.extend(object_subject(catalog, face, false));
    output.text(" to the battlefield under its owner's control.");
    Ok(output.finish())
}
