//! Decode exert outcomes from the same typed programs the engine executes.
use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, ability_activation_prefix, number, object_subject};
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProposalKind};

pub(super) fn draw(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("exert trigger"))?;
    if trigger.event != TriggerEventKind::ExertedAsAttacker
        || trigger.subject != TriggerSubject::Source
        || !trigger.additional_events.is_empty()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "exert attack draw axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "exert draw program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [_, count] = decoder.unique_proposal(ProposalKind::Draw)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "exert draw operands",
        ));
    };
    let count = decoder.integer(*count)?;
    let mut output = TokenBuilder::default();
    output.text("You may exert ");
    output.extend(object_subject(catalog, face, false));
    output.text(" as it attacks. When you do, draw ");
    if count == 1 {
        output.text("a card.");
    } else {
        output.token(number(count, NumberStyle::Word));
        output.text(" cards.");
    }
    Ok(output.finish())
}

pub(super) fn action(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("exert program"))?;
    let [target, player] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape("exert parameters"));
    };
    if !matches!(program.operations.as_slice(), [Operation::ApplyAction {
        kind: ActionKind::ExertObject, inputs, continuation_slot: None, item_bound: 1 }, Operation::Return] if inputs == &[*target, *player])
    {
        return Err(RulesTextErrorKind::InvalidProgramShape("exert operation"));
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Exert ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}
