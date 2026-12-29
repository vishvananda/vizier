//! Shared admission for a fixed token batch or a batch counted by damage to the controller.

use vizier_rules::{
    Capability, CaptureKind, Operation, Program, ProgramKind, ProposalKind, ValueType,
};

use crate::{AbilityDefinition, AbilityKind, AbilityTrait};

/// Accepts only the ordinary token proposal guarded by an outer optional decision.
#[must_use]
pub fn supports(ability: &AbilityDefinition, program: &Program) -> bool {
    ability.kind == AbilityKind::Triggered
        && ability.traits.contains(&AbilityTrait::OptionalResolution)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.condition_program.is_none() && trigger.intervening_condition.is_none()
        })
        && ability.token_definitions.len() == 1
        && ability.targets.is_empty()
        && ability.mode_choice.is_none()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_number_choice.is_none()
        && (fixed_controller_token_proposal(program) || damage_to_controller(ability, program))
}

fn fixed_controller_token_proposal(program: &Program) -> bool {
    let ([definition, player], [capture]) =
        (program.parameters.as_slice(), program.captures.as_slice())
    else {
        return false;
    };
    let [Operation::Capture { capture_tag, value }, operations @ ..] =
        program.operations.as_slice()
    else {
        return false;
    };
    if program.kind != ProgramKind::TriggerResolution
        || program.required_capabilities.len() != 1
        || !program
            .required_capabilities
            .contains(&Capability::CreateTokenProposal)
        || definition.value_type != ValueType::Definition
        || player.value_type != ValueType::Player
        || capture.kind != CaptureKind::ControllerAtCreation
        || capture.value_type != ValueType::Player
        || capture.tag != *capture_tag
        || value != player
    {
        return false;
    }
    let (operations, tapped) = match operations {
        [Operation::ConstBool { out, value: true }, tail @ ..]
            if out.value_type == ValueType::Bool =>
        {
            (tail, Some(*out))
        }
        operations => (operations, None),
    };
    let [
        Operation::ConstInt { out: count, value },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs,
        },
        Operation::Return,
    ] = operations
    else {
        return false;
    };
    count.value_type == ValueType::Int
        && (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(value)
        && match (tapped, inputs.as_slice()) {
            (None, [token, recipient, amount]) => {
                [token, recipient, amount] == [definition, player, count]
            }
            (Some(tapped), [token, recipient, amount, arrival]) => {
                [token, recipient, amount] == [definition, player, count] && *arrival == tapped
            }
            _ => false,
        }
}

/// The damage observer supplies one positive integer for this event. Only
/// the controller receives the tokens and the choice has no object targets.
fn damage_to_controller(ability: &AbilityDefinition, program: &Program) -> bool {
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    let [definition, player, amount] = program.parameters.as_slice() else {
        return false;
    };
    trigger.event == crate::TriggerEventKind::Damage
        && trigger.subject == crate::TriggerSubject::DamageRecipientController
        && trigger.additional_events.is_empty()
        && trigger.object_filter.is_none()
        && trigger.observation_condition.is_none()
        && trigger.captures.is_empty()
        && program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && program.required_capabilities.len() == 1
        && program
            .required_capabilities
            .contains(&Capability::CreateTokenProposal)
        && definition.value_type == ValueType::Definition
        && player.value_type == ValueType::Player
        && amount.value_type == ValueType::Int
        && matches!(program.operations.as_slice(), [
            Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs },
            Operation::Return,
        ] if inputs.as_slice() == [*definition, *player, *amount])
}
