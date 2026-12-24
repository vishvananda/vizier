//! The tokens that one resolution created and handed to its delayed trigger
//! (603.7c). The recipient learns a list of public objects, one per token.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, DefinitionCatalog, TriggerEventKind,
};
use vizier_rules::{
    ActionKind, CREATED_OBJECTS_CAPTURE, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProposalKind,
};

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    let Some(producer) = catalog
        .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    ability.kind == AbilityKind::Triggered
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::StepOrPhase && trigger.step.is_some()
        })
        && catalog.linked_ability_pair(producer.id) == Some(ability.id)
        && producer
            .programs
            .resolution
            .into_iter()
            .chain(
                producer
                    .mode_choice
                    .iter()
                    .flat_map(|choice| choice.modes.iter().map(|mode| mode.program)),
            )
            .filter_map(|id| catalog.program(id))
            .any(schedules_created_tokens)
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(payload)
        // A replacement can create no token. The trigger then follows none.
        && values.len() <= usize::from(MAXIMUM_BOUNDED_ITEMS)
        && values.iter().all(|value| match value {
            TypedValue::Object(_) => true,
            TypedValue::AbilityDefinition(_)
            | TypedValue::BasicLandType(_)
            | TypedValue::Bool(_)
            | TypedValue::CardDefinition(_)
            | TypedValue::CardName(_)
            | TypedValue::Color(_)
            | TypedValue::Component(_)
            | TypedValue::Integer(_)
            | TypedValue::KeywordAbility(_)
            | TypedValue::Player(_)
            | TypedValue::CreatureType(_)
            | TypedValue::CardType(_)
            | TypedValue::Rule(_) => false,
        })
}

fn payload(program: &Program) -> bool {
    *program == vizier_content_magic::captured_set_exile_program()
        || *program == vizier_content_magic::mobilize_program::sacrifice_program()
        || vizier_content_magic::is_captured_set_destroy(program)
}

/// The capture names the result of a creation of the same program, and a
/// schedule follows it.
fn schedules_created_tokens(program: &Program) -> bool {
    let operations = &program.operations;
    let Some((index, captured)) = operations
        .iter()
        .enumerate()
        .find_map(|(index, operation)| {
            if let Operation::Capture {
                capture_tag: CREATED_OBJECTS_CAPTURE,
                value,
            } = operation
            {
                Some((index, *value))
            } else {
                None
            }
        })
    else {
        return false;
    };
    let (before, after) = operations.split_at(index);
    before.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEventWithResult {
                out,
                kind: ProposalKind::CreateToken | ProposalKind::CreateTokenCopy,
                ..
            } if *out == captured
        )
    }) && after.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                ..
            }
        )
    })
}
