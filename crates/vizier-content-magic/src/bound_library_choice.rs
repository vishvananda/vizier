//! Contract for a resolving object that supplies a library selection to its program.

use vizier_rules::{
    ActionKind, CaptureKind, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind,
    Register, SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, AdditionalCostDefinition,
    NumberExpr, ResolutionObjectChoiceDefinition, TargetPredicate, TriggerEventKind, TriggerPlayer,
};

/// A private controller selection supplied to the program as an object set.
#[must_use]
pub fn choice<'a>(
    ability: &'a AbilityDefinition,
    program: &Program,
) -> Option<&'a ResolutionObjectChoiceDefinition> {
    let [owner, objects] = program.parameters.as_slice() else {
        return None;
    };
    let choice = ability.resolution_object_choice.as_deref()?;
    let operations = resolution_operations(ability, program, *owner)?;
    if !ability.targets.is_empty()
        || ability.mode_choice.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_payment.is_some()
        || (ability.kind == AbilityKind::Activated
            && ability.additional_costs.iter().any(|cost| {
                !matches!(
                    cost,
                    AdditionalCostDefinition::PayLife(NumberExpr::Constant(_))
                )
            }))
        || owner.value_type != ValueType::Player
        || objects.value_type != ValueType::ObjectSet
        || choice.minimum != 0
        || !(1..=MAXIMUM_BOUNDED_ITEMS).contains(&choice.maximum)
        || choice.reveal
        || choice.source_player != TriggerPlayer::AbilityController
        || choice.chooser != TriggerPlayer::AbilityController
        || !matches!(
            choice.predicate,
            TargetPredicate::ZoneCards {
                zone: AbilityZone::Library,
                ..
            } | TargetPredicate::SourceControllerZoneCards {
                zone: AbilityZone::Library,
                ..
            } | TargetPredicate::SourceControllerZoneCardsWithAnySubtype {
                zone: AbilityZone::Library,
                ..
            }
        )
    {
        return None;
    }
    if choice.maximum == 1 && ability.kind != AbilityKind::Activated {
        return Some(choice);
    }
    if moves_selection(operations, *owner, *objects, choice.maximum) {
        return Some(choice);
    }
    // A staged result uses the resolving object's choice slots. Announcement
    // costs cannot occupy those same slots while the order is pending.
    if choice.maximum > 1
        && (ability.kind == AbilityKind::Activated || !ability.additional_costs.is_empty())
    {
        return None;
    }

    // The order prompt owns the last effect. Earlier instructions may reveal
    // the result and shuffle other cards without changing its incarnations.
    let [
        prefix @ ..,
        Operation::ConstBool { out: end, .. },
        Operation::ApplyAction {
            kind: ActionKind::ReorderLibraryObjects,
            inputs,
            continuation_slot: None,
            item_bound,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    if inputs.as_slice() != [*owner, *objects, *end] || *item_bound != choice.maximum {
        return None;
    }
    reveal_prefix(prefix, *owner, *objects, true)?.then_some(choice)
}

/// Whether placement consumes a second decision after the search.
#[must_use]
pub fn requests_order(program: &Program) -> bool {
    matches!(
        program.operations.as_slice(),
        [
            ..,
            Operation::ApplyAction {
                kind: ActionKind::ReorderLibraryObjects,
                ..
            },
            Operation::Return
        ]
    )
}

fn moves_selection(
    operations: &[Operation],
    owner: Register,
    objects: Register,
    bound: u16,
) -> bool {
    let [effects @ .., Operation::Return] = operations else {
        return false;
    };
    let Some(index) = effects
        .iter()
        .position(|operation| matches!(operation, Operation::Simultaneous { .. }))
    else {
        return false;
    };
    let (prefix, effects) = effects.split_at(index);
    let [movement, suffix @ ..] = effects else {
        return false;
    };
    crate::bound_library_move::decode(movement, owner, objects, bound).is_some()
        && reveal_prefix(prefix, owner, objects, false).is_some()
        && suffix.iter().all(|operation| {
            matches!(operation, Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            inputs,
            continuation_slot: None,
            item_bound,
        } if inputs.as_slice() == [owner] && *item_bound == bound)
        })
}

fn reveal_prefix(
    operations: &[Operation],
    owner: Register,
    objects: Register,
    allow_exclusion_shuffle: bool,
) -> Option<bool> {
    let mut viewers = None;
    let mut revealed = false;
    for operation in operations {
        match operation {
            Operation::Select {
                out,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs,
                ..
            } if inputs.is_empty() => viewers = Some(*out),
            Operation::ProposeEvent {
                kind: ProposalKind::Reveal,
                inputs,
            } if viewers.is_some_and(|all| inputs.as_slice() == [objects, all]) => revealed = true,
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                inputs,
                continuation_slot: None,
                ..
            } if allow_exclusion_shuffle && revealed && inputs.as_slice() == [owner, objects] => {}
            _ => return None,
        }
    }
    Some(revealed)
}

fn resolution_operations<'a>(
    ability: &AbilityDefinition,
    program: &'a Program,
    owner: Register,
) -> Option<&'a [Operation]> {
    match (ability.kind, program.kind, program.operations.as_slice()) {
        (AbilityKind::Spell | AbilityKind::Activated, ProgramKind::Resolution, operations) => {
            Some(operations)
        }
        (
            AbilityKind::Triggered,
            ProgramKind::TriggerResolution,
            [Operation::Capture { capture_tag, value }, operations @ ..],
        ) if *value == owner
            && !ability.traits.contains(&AbilityTrait::OptionalResolution)
            // The engine tests an intervening "if" before it offers the
            // choice (rule 603.4).
            && ability.trigger.as_deref().is_some_and(|trigger| {
                matches!(trigger.event, TriggerEventKind::SagaChapter(_))
                    || crate::card_shape::is_source_entry_trigger(&crate::TriggerDefinition {
                        condition_program: None,
                        intervening_condition: None,
                        ..trigger.clone()
                    })
            })
            && program.captures.iter().any(|capture| {
                capture.tag == *capture_tag && capture.kind == CaptureKind::ControllerAtCreation
            }) =>
        {
            Some(operations)
        }
        _ => None,
    }
}
