use vizier_rules::{Operation, ProposalKind, QueryKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};

use super::super::super::decode::ProgramDecoder;
use super::super::super::fragments::{TokenBuilder, attached_subject};
use super::super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached damage capture trigger",
        ))?;
    if !ability.targets.is_empty()
        || !valid_damage_axes(trigger)
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached damage capture axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached damage capture resolution",
        ))?;

    if program.kind != vizier_rules::ProgramKind::TriggerResolution {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached damage resolution kind",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(attached_subject(catalog, face, false)?);
    match trigger.subject {
        TriggerSubject::DamageRecipientAttachedObject => {
            render_received_damage(program, &mut output)?;
        }
        TriggerSubject::AttachedObject => {
            render_reflected_damage(program, &mut output)?;
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attached damage capture subject",
            ));
        }
    }
    Ok(output.finish())
}

fn valid_damage_axes(trigger: &crate::TriggerDefinition) -> bool {
    trigger.event == TriggerEventKind::Damage
        && trigger.controller_scope == TriggerControllerScope::Any
        && trigger.object_filter.is_none()
        && trigger.additional_events.is_empty()
        && trigger.step.is_none()
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && !trigger.exclude_source
        && trigger.captures.is_empty()
        && trigger.observation_condition.is_none()
}

fn render_received_damage(
    program: &vizier_rules::Program,
    output: &mut TokenBuilder,
) -> Result<(), RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(program)?;
    if let [subject, amount] = program.parameters.as_slice()
        && program.captures.is_empty()
        && subject.value_type == ValueType::Player
        && amount.value_type == ValueType::Int
        && let [player, proposed_amount] = decoder.proposal(ProposalKind::LifeChange)?
        && player == subject
        && proposed_amount == amount
        && decoder.number(*amount)? == crate::NumberExpr::Variable(crate::NumberVariable::ChosenX)
    {
        output.text(" is dealt damage, you gain that much life.");
        return Ok(());
    }

    if let [subject, amount] = program.parameters.as_slice()
        && subject.value_type == ValueType::Object
        && amount.value_type == ValueType::Int
        && captured_controller_damage(program, *subject, *amount)
    {
        output.text(" is dealt damage, it deals that much damage to its controller.");
        return Ok(());
    }

    if let [subject, amount] = program.parameters.as_slice()
        && subject.value_type == ValueType::Object
        && amount.value_type == ValueType::Int
        && source_controller_damage(program, *subject, *amount)
    {
        output.text(
            " is dealt damage, this Aura deals that much damage to that creature's controller.",
        );
        return Ok(());
    }
    Err(RulesTextErrorKind::InvalidProgramShape(
        "attached received-damage resolution",
    ))
}

fn captured_controller_damage(
    program: &vizier_rules::Program,
    subject: vizier_rules::Register,
    amount: vizier_rules::Register,
) -> bool {
    let [
        Operation::Capture {
            capture_tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
            value,
        },
        Operation::Query {
            out: controller,
            kind: QueryKind::Controller,
            inputs,
        },
        Operation::AsTarget { out: target, input },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: proposal_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.captures
        == [vizier_rules::CaptureSpec {
            tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
            kind: vizier_rules::CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }]
        && *value == subject
        && inputs == &[subject]
        && *input == *controller
        && proposal_inputs == &[*target, amount]
}

/// The resolving Aura, not the observed creature, deals the damage.
fn source_controller_damage(
    program: &vizier_rules::Program,
    subject: vizier_rules::Register,
    amount: vizier_rules::Register,
) -> bool {
    let [
        Operation::Query {
            out: controller,
            kind: QueryKind::Controller,
            inputs,
        },
        Operation::AsTarget { out: target, input },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: proposal_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.captures.is_empty()
        && inputs == &[subject]
        && *input == *controller
        && proposal_inputs == &[*target, amount]
}

fn render_reflected_damage(
    program: &vizier_rules::Program,
    output: &mut TokenBuilder,
) -> Result<(), RulesTextErrorKind> {
    let [subject, amount] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached reflection parameters",
        ));
    };
    if subject.value_type != ValueType::Object
        || amount.value_type != ValueType::Int
        || !captured_object_damage(program, *subject, *amount)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached reflection resolution",
        ));
    }
    output.text(" deals damage, this Aura deals that much damage to that creature.");
    Ok(())
}

fn captured_object_damage(
    program: &vizier_rules::Program,
    subject: vizier_rules::Register,
    amount: vizier_rules::Register,
) -> bool {
    let [
        Operation::AsTarget { out: target, input },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.captures.is_empty() && *input == subject && inputs == &[*target, amount]
}
