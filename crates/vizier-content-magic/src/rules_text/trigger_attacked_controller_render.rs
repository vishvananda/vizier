//! Decode the per-attacker controller life loss from typed trigger and operations.
use super::super::fragments::TokenBuilder;
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, DefinitionCatalog, NumberExpr, TriggerControllerScope, TriggerEventKind,
    TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, QueryKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attacked controller life loss");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::AttackersDeclared
        || trigger.subject != TriggerSubject::AttackerAgainstController
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.step.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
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
            inputs,
        },
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: change,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || subject.value_type != ValueType::Object
        || inputs.as_slice() != [*subject]
        || player.value_type != ValueType::Player
        || amount.value_type != ValueType::Int
        || change.as_slice() != [*player, *amount]
        || *value >= 0
    {
        return Err(invalid());
    }
    let amount = value.checked_neg().ok_or_else(invalid)?;
    let mut out = TokenBuilder::default();
    out.text("Whenever a creature attacks you or a planeswalker you control, that creature's controller loses ");
    out.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    out.text(" life.");
    Ok(out.finish())
}
