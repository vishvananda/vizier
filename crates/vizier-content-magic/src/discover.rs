//! Source-independent admission of direct and staged discover procedures.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::{NumberExpr, NumberVariable};
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, ValueType};

/// The printed limit of a direct procedure, including the chosen-X parameter.
/// Compound procedures are decoded by their composition owner.
#[must_use]
pub fn discover_limit(program: &Program) -> Option<NumberExpr> {
    let [player, rest @ ..] = program.parameters.as_slice() else {
        return None;
    };
    if player.value_type != ValueType::Player
        || !program.captures.is_empty()
        || !matches!(
            program.kind,
            ProgramKind::Resolution | ProgramKind::TriggerResolution
        )
    {
        return None;
    }
    let (limit, quantity, tail) = match (rest, program.operations.as_slice()) {
        ([], [Operation::ConstInt { out, value }, tail @ ..])
            if *value >= 0 && out.value_type == ValueType::Int =>
        {
            (NumberExpr::Constant(*value), *out, tail)
        }
        ([quantity], tail) if quantity.value_type == ValueType::Int => (
            NumberExpr::Variable(NumberVariable::ChosenX),
            *quantity,
            tail,
        ),
        _ => return None,
    };
    matches!(tail, [Operation::ApplyAction {
        kind: ActionKind::Discover, inputs, continuation_slot: Some(0), item_bound
    }, Operation::Return] if inputs.as_slice() == [*player, quantity]
        && *item_bound == vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    .then_some(limit)
}

/// Whether a resolution program runs only read-only operations to compute its
/// limit before ending in a direct discover action (rule 701.57a).
#[must_use]
pub fn is_computed_discover_program(program: &Program) -> bool {
    if !matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) {
        return false;
    }
    let [
        prefix @ ..,
        Operation::ApplyAction {
            kind: ActionKind::Discover,
            inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [player, quantity] = inputs.as_slice() else {
        return false;
    };
    player.value_type == ValueType::Player
        && quantity.value_type == ValueType::Int
        && *item_bound == vizier_rules::MAXIMUM_BOUNDED_ITEMS
        && prefix.iter().all(vizier_rules::choice_prefix::read_only)
}

/// Whether a discover follows or precedes other effects of a staged sequence
/// (rules 608.2c and 701.57a). Linear in the program.
#[must_use]
pub fn is_staged_discover_program(program: &Program) -> bool {
    let discovers = |operation: &Operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::Discover | ActionKind::DiscoverWithResult,
                ..
            }
        )
    };
    vizier_rules::choice_prefix::ChoicePosition::find(&program.operations, &discovers)
        .is_some_and(|found| !found.is_empty())
        && vizier_rules::choice_prefix::staged_sequence(program)
}

/// Admit the pinned direct, computed-limit, staged, or targeted-prefix
/// procedure.
#[must_use]
pub fn is_discover_procedure(
    catalog: &crate::DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> bool {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| {
            discover_limit(program).is_some()
                || is_computed_discover_program(program)
                || is_staged_discover_program(program)
        })
        || crate::rules_text::is_targeted_discover(catalog, ability)
}
