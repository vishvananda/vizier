use vizier_rules::{Operation, ProgramKind, ProposalKind, QueryKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, SourceTapCondition,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};

use super::{RulesTextErrorKind, RulesTextToken, TokenBuilder, attached_subject};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached combat life-loss trigger");
    let trigger = super::trigger(ability)?;
    let program = super::resolution_program(catalog, ability)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::AttackersDeclared
        || trigger.additional_events != [TriggerEventKind::BecomesBlocking]
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::AttachedObject
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
    {
        return Err(invalid());
    }
    let [subject] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: player,
            kind: QueryKind::Controller,
            inputs: query_inputs,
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
    if subject.value_type != ValueType::Object
        || player.value_type != ValueType::Player
        || amount.value_type != ValueType::Int
        || query_inputs.as_slice() != [*subject]
        || proposal_inputs.as_slice() != [*player, *amount]
        || *value >= 0
    {
        return Err(invalid());
    }
    let loss = value.checked_abs().ok_or_else(invalid)?;

    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(" attacks or blocks, its controller loses ");
    output.token(super::number(loss));
    output.text(" life.");
    Ok(output.finish())
}
