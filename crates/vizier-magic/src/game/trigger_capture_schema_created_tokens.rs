//! The objects that one resolution created, or took as a set, and handed to
//! its delayed trigger (603.7c). The recipient learns a list of public
//! objects, one per member.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, DefinitionCatalog, TriggerEventKind,
};
use vizier_rules::{
    ActionKind, CREATED_OBJECTS_CAPTURE, MAXIMUM_BOUNDED_ITEMS, Operation,
    PERFORMED_ENTRIES_CAPTURE, Program, ProposalKind, Register,
};

pub(in crate::game) fn valid<O, C>(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue<O, C>],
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

/// The capture names what a creation of the same program made, and a schedule
/// follows it. That is the result of the creation, or the new entries of this
/// resolution when several instructions or visits create.
pub(in crate::game) fn schedules_created_tokens(program: &Program) -> bool {
    block_schedules(&program.operations)
}

/// Whether this block, or a block inside it such as an "if you do", captures
/// what it created and schedules an ability for it.
fn block_schedules(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .any(block_schedules)
    }) || operations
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
        .is_some_and(|(index, captured)| {
            let (before, after) = operations.split_at(index);
            (before.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ProposeEventWithResult {
                        out,
                        kind: ProposalKind::CreateToken | ProposalKind::CreateTokenCopy,
                        ..
                    } if *out == captured
                )
            }) || before.iter().any(creates) && new_entries(before, captured)
                || before.iter().any(|operation| visits(operation, captured)))
                && after.iter().any(|operation| {
                    matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::ScheduleProgram,
                            ..
                        }
                    )
                })
        })
}

/// Whether the operation, or one in its blocks, acts on each member of the
/// set: the program then took that set, and "those" objects are its members.
fn visits(operation: &Operation, set: Register) -> bool {
    matches!(operation, Operation::ForEach { collection, .. } if *collection == set)
        || vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .any(|block| block.iter().any(|inner| visits(inner, set)))
}

/// Whether the operation, or one in its blocks, creates a token.
fn creates(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken | ProposalKind::CreateTokenCopy,
            ..
        } | Operation::ProposeEventWithResult {
            kind: ProposalKind::CreateToken | ProposalKind::CreateTokenCopy,
            ..
        }
    ) || vizier_rules::register_flow::blocks(operation)
        .into_iter()
        .any(|block| block.iter().any(creates))
}

/// Whether the register holds the entries that a read of the running total
/// gives after an earlier one.
fn new_entries(before: &[Operation], captured: Register) -> bool {
    before.iter().any(|operation| {
        matches!(operation, Operation::SelectMatching { out, objects, .. }
            if *out == captured
                && before.iter().any(|load| matches!(load,
                    Operation::LoadCapture { out, capture_tag: PERFORMED_ENTRIES_CAPTURE }
                        if out == objects)))
    })
}
