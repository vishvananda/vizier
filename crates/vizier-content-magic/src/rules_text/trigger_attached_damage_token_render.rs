//! Reconstruct attached-creature damage triggers that create one token per damage.
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate, TriggerEventKind,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, QueryKind, ValueType};

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::misc_render::append_token_characteristics;
use super::token::RulesTextErrorKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<super::RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached damage token trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != crate::AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [crate::AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || !unqualified(trigger)
        || !trigger.captures.is_empty()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.step.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.event != TriggerEventKind::Damage
    {
        return Err(invalid());
    }
    let recipient = match (
        trigger.subject,
        trigger.object_filter.as_ref(),
        trigger.controller_scope,
    ) {
        (
            crate::TriggerSubject::DamageRecipientAttachedObject,
            None,
            crate::TriggerControllerScope::Any,
        ) => Recipient::SubjectController,
        (
            crate::TriggerSubject::AttachedObjectCombatDamage,
            Some(TargetPredicate::Player),
            crate::TriggerControllerScope::Any,
        ) => Recipient::AbilityController,
        _ => return Err(invalid()),
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    ProgramDecoder::new(program)?;
    if program.kind != ProgramKind::TriggerResolution {
        return Err(invalid());
    }
    let valid_program = match recipient {
        Recipient::SubjectController => {
            let [subject, amount, definition] = program.parameters.as_slice() else {
                return Err(invalid());
            };
            let [
                Operation::Query {
                    out: controller,
                    kind: QueryKind::Controller,
                    inputs: query_inputs,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    inputs,
                },
                Operation::Return,
            ] = program.operations.as_slice()
            else {
                return Err(invalid());
            };
            subject.value_type == ValueType::Object
                && amount.value_type == ValueType::Int
                && definition.value_type == ValueType::Definition
                && controller.value_type == ValueType::Player
                && query_inputs.as_slice() == [*subject]
                && inputs.as_slice() == [*definition, *controller, *amount]
        }
        Recipient::AbilityController => {
            let [controller, amount, definition] = program.parameters.as_slice() else {
                return Err(invalid());
            };
            let [
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    inputs,
                },
                Operation::Return,
            ] = program.operations.as_slice()
            else {
                return Err(invalid());
            };
            controller.value_type == ValueType::Player
                && amount.value_type == ValueType::Int
                && definition.value_type == ValueType::Definition
                && inputs.as_slice() == [*definition, *controller, *amount]
        }
    };
    if !valid_program {
        return Err(invalid());
    }
    let [token_id] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    let token = catalog.token(*token_id).ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.text(match recipient {
        Recipient::SubjectController => {
            "Whenever enchanted creature is dealt damage, its controller creates that many "
        }
        Recipient::AbilityController => {
            "Whenever enchanted creature deals combat damage to a player, create that many "
        }
    });
    append_token_characteristics(&mut output, token);
    output.text("tokens.");
    Ok(output.finish())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Recipient {
    SubjectController,
    AbilityController,
}

/// Qualifications absent from these canonical attached-trigger clauses.
pub(super) fn unqualified(trigger: &crate::TriggerDefinition) -> bool {
    trigger.additional_events.is_empty()
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.observation_condition.is_none()
        && !trigger.exclude_source
}
