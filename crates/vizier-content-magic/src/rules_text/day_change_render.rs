//! The typed designation subscription with its ordinary controller draw proposal.
use super::{
    decode::ProgramDecoder,
    fragments::TokenBuilder,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, NumberExpr,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::ProposalKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    append_prefix(&mut output, ability)?;
    let invalid = || RulesTextErrorKind::InvalidProgramShape("day/night change draw");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(program)?;
    let [_, count] = decoder.unique_proposal(ProposalKind::Draw)? else {
        return Err(invalid());
    };
    if decoder.number(*count)? != NumberExpr::Constant(1) {
        return Err(invalid());
    }
    output.text(", draw a card.");
    Ok(output.finish())
}

pub(super) fn append_prefix(
    output: &mut TokenBuilder,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("day/night change trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::DayNightChanged
        || trigger.subject != TriggerSubject::Any
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.step.is_some()
        || trigger.object_filter.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    output.text("Whenever day becomes night or night becomes day");
    Ok(())
}
