use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, NumberExpr, PermanentType,
    TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, QueryKind, ValueType};

use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use super::trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix, number};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached land tap life loss");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let land = catalog
        .registries
        .card_types
        .id_for(PermanentType::Land.oracle_name())
        .ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::PermanentTapped
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![land]))
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [subject] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: player,
            kind: QueryKind::Controller,
            inputs: controller_inputs,
        },
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: proposal_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || subject.value_type != ValueType::Object
        || player.value_type != ValueType::Player
        || amount.value_type != ValueType::Int
        || controller_inputs.as_slice() != [*subject]
        || proposal_inputs.as_slice() != [*player, *amount]
    {
        return Err(invalid());
    }
    let amount = value
        .checked_neg()
        .filter(|amount| *amount > 0)
        .ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    if !matches!(
        append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?,
        SimpleTriggerContext::AttachedTapped(_)
    ) {
        return Err(invalid());
    }
    output.text(", its controller loses ");
    output.token(number(NumberExpr::Constant(amount)));
    output.text(" life.");
    Ok(output.finish())
}
