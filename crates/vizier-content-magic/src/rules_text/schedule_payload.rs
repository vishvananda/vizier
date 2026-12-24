//! Delayed payloads and linked trigger metadata have independent contracts.

use vizier_rules::{
    ActionKind, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind,
    ScheduleBoundaryKind, SelectorKind, ValueType,
};

use super::schedule_decode::action;
use crate::{
    AbilityDefinition, DefinitionCatalog, TriggerDefinition, TriggerEventKind, TriggerStep,
};

#[derive(Clone, Copy)]
pub(super) enum PayloadAction {
    Destroy { regeneration_allowed: bool },
    Sacrifice,
    RandomSacrifice,
    SacrificeBoth,
    OwnerHand,
    Exile,
    Draw,
}

pub(super) struct Payload {
    pub action: PayloadAction,
    pub attacked: Option<bool>,
}

pub(super) fn linked_payload<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
    boundary: Option<ScheduleBoundaryKind>,
) -> Option<(Payload, &'a TriggerDefinition)> {
    let (linked, trigger) = linked_companion(catalog, ability, boundary)?;
    let payload = decode(catalog.program(linked.programs.resolution?)?)?;
    Some((payload, trigger))
}

pub(super) fn linked_companion<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
    boundary: Option<ScheduleBoundaryKind>,
) -> Option<(&'a AbilityDefinition, &'a TriggerDefinition)> {
    let linked = catalog.ability(catalog.linked_ability_pair(ability.id)?)?;
    let trigger = linked.trigger.as_ref()?;
    if linked.owner != ability.owner || !plain_trigger(trigger) {
        return None;
    }
    match boundary {
        Some(boundary) => {
            let step = TriggerStep::from(boundary.step);
            if trigger.event != TriggerEventKind::StepOrPhase
                || trigger.step != Some(step)
                || trigger.from_zone.is_some()
                || trigger.to_zone.is_some()
            {
                return None;
            }
        }
        None if trigger.event != TriggerEventKind::ZoneChange
            || trigger.step.is_some()
            || trigger.from_zone.is_none()
            || trigger.to_zone.is_none() =>
        {
            return None;
        }
        None => {}
    }
    Some((linked, trigger))
}

pub(super) fn plain_trigger(trigger: &TriggerDefinition) -> bool {
    plain_trigger_with_subject(trigger, crate::TriggerSubject::Any)
}

pub(super) fn plain_trigger_with_subject(
    trigger: &TriggerDefinition,
    subject: crate::TriggerSubject,
) -> bool {
    trigger.additional_events.is_empty()
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.observation_condition.is_none()
        && trigger.object_filter.is_none()
        && trigger.controller_scope == crate::TriggerControllerScope::Any
        && trigger.subject == subject
        && !trigger.exclude_source
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && trigger.captures.is_empty()
}

fn decode(program: &Program) -> Option<Payload> {
    if program.kind != ProgramKind::TriggerResolution || !program.captures.is_empty() {
        return None;
    }
    if let Some(payload) = owner_hand(program) {
        return Some(payload);
    }
    match program.operations.as_slice() {
        [
            Operation::AsObjectSet {
                out: candidates,
                input: subject,
            },
            Operation::Select {
                out: sacrifices,
                selector: vizier_rules::SelectorKind::ObjectsInSetControlledByPlayer,
                inputs,
                maximum: 1,
            },
            sacrifice,
            Operation::Return,
        ] => {
            let [captured, controller] = program.parameters.as_slice() else {
                return None;
            };
            (captured.value_type == ValueType::Object
                && controller.value_type == ValueType::Player
                && captured == subject
                && inputs.as_slice() == [*candidates, *controller]
                && action(sacrifice, ActionKind::BatchSacrifice, &[*sacrifices]))
            .then_some(Payload {
                action: PayloadAction::Sacrifice,
                attacked: None,
            })
        }
        [
            Operation::ConstInt {
                out: quantity,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs,
            },
            Operation::Return,
        ] => {
            let [controller] = program.parameters.as_slice() else {
                return None;
            };
            (quantity.value_type == ValueType::Int
                && controller.value_type == ValueType::Player
                && inputs.as_slice() == [*controller, *quantity])
            .then_some(Payload {
                action: PayloadAction::Draw,
                attacked: None,
            })
        }
        [
            Operation::Query {
                out: current,
                kind: QueryKind::CurrentObject | QueryKind::ImmediateSuccessor,
                inputs: current_inputs,
            },
            Operation::AsTarget {
                out: target,
                input: target_input,
            },
            Operation::ResolveRegion {
                out: destination,
                kind: RegionKind::Exile,
                owner: None,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs,
            },
            Operation::Return,
        ] => {
            let [subject, controller] = program.parameters.as_slice() else {
                return None;
            };
            (subject.value_type == ValueType::Object
                && controller.value_type == ValueType::Player
                && current.value_type == ValueType::Object
                && current_inputs.as_slice() == [*subject]
                && *target_input == *current
                && inputs.as_slice() == [*target, *destination, *controller])
            .then_some(Payload {
                action: PayloadAction::Exile,
                attacked: None,
            })
        }
        [
            Operation::Query {
                out: attacked,
                kind: QueryKind::ObjectAttackedThisTurn,
                inputs,
            },
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
            Operation::Return,
        ] => {
            let [subject] = program.parameters.as_slice() else {
                return None;
            };
            if subject.value_type != ValueType::Object
                || attacked.value_type != ValueType::Bool
                || inputs.as_slice() != [*subject]
                || condition != attacked
            {
                return None;
            }
            let (destroy, attacked) = match (then_operations.is_empty(), else_operations.is_empty())
            {
                (false, true) => (then_operations, true),
                (true, false) => (else_operations, false),
                _ => return None,
            };
            let [Operation::AsTarget { out: target, input }, rest @ ..] = destroy.as_slice() else {
                return None;
            };
            if input != subject {
                return None;
            }
            let regeneration_allowed = destroy_action(rest, *target)?;
            Some(Payload {
                action: PayloadAction::Destroy {
                    regeneration_allowed,
                },
                attacked: Some(attacked),
            })
        }
        [
            Operation::Select {
                out: candidates,
                selector: SelectorKind::ObjectsFromPair,
                inputs: pair,
                maximum: 2,
            },
            Operation::Select {
                out: sacrifices,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: filter,
                maximum: 2,
            },
            Operation::ApplyAction {
                kind: ActionKind::BatchSacrifice,
                inputs,
                continuation_slot: None,
                item_bound: 2,
            },
            Operation::Return,
        ] => {
            let [first, second, controller] = program.parameters.as_slice() else {
                return None;
            };
            (first.value_type == ValueType::Object
                && second.value_type == ValueType::Object
                && controller.value_type == ValueType::Player
                && pair.as_slice() == [*first, *second]
                && filter.as_slice() == [*candidates, *controller]
                && inputs.as_slice() == [*sacrifices])
            .then_some(Payload {
                action: PayloadAction::SacrificeBoth,
                attacked: None,
            })
        }
        [operations @ .., Operation::Return] => {
            let [subject] = program.parameters.as_slice() else {
                return None;
            };
            if subject.value_type != ValueType::Target {
                return None;
            }
            let kind = if let Some(regeneration_allowed) = destroy_action(operations, *subject) {
                PayloadAction::Destroy {
                    regeneration_allowed,
                }
            } else if let [operation] = operations
                && action(operation, ActionKind::CoinFlipTargetSacrifice, &[*subject])
            {
                PayloadAction::RandomSacrifice
            } else if let [operation] = operations
                && action(operation, ActionKind::SacrificeObject, &[*subject])
            {
                PayloadAction::Sacrifice
            } else {
                return None;
            };
            Some(Payload {
                action: kind,
                attacked: None,
            })
        }
        _ => None,
    }
}

fn owner_hand(program: &Program) -> Option<Payload> {
    if *program == crate::scheduled_exile_return::program() {
        return Some(Payload {
            action: PayloadAction::OwnerHand,
            attacked: None,
        });
    }
    match program.operations.as_slice() {
        [
            Operation::AsTarget {
                out: target,
                input: retained,
            },
            Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: owner_inputs,
            },
            Operation::ResolveRegion {
                out: destination,
                kind: RegionKind::Hand,
                owner: Some(region_owner),
            },
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::ZoneMove,
                inputs,
            },
            Operation::Return,
        ] => {
            let [subject, controller] = program.parameters.as_slice() else {
                return None;
            };
            (subject.value_type == ValueType::Object
                && controller.value_type == ValueType::Player
                && target.value_type == ValueType::Target
                && *retained == *subject
                && owner_inputs.as_slice() == [*target]
                && *owner == *region_owner
                && inputs.as_slice() == [*target, *destination, *controller])
            .then_some(Payload {
                action: PayloadAction::OwnerHand,
                attacked: None,
            })
        }
        [
            Operation::Query {
                out: current,
                kind: QueryKind::CurrentObject,
                inputs: current_inputs,
            },
            Operation::AsTarget {
                out: target,
                input: target_input,
            },
            Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: owner_inputs,
            },
            Operation::ResolveRegion {
                out: destination,
                kind: RegionKind::Hand,
                owner: Some(region_owner),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs,
            },
            Operation::Return,
        ] => {
            let [subject, controller] = program.parameters.as_slice() else {
                return None;
            };
            (subject.value_type == ValueType::Object
                && controller.value_type == ValueType::Player
                && current.value_type == ValueType::Object
                && current_inputs.as_slice() == [*subject]
                && target.value_type == ValueType::Target
                && *target_input == *current
                && owner_inputs.as_slice() == [*target]
                && *owner == *region_owner
                && inputs.as_slice() == [*target, *destination, *controller])
            .then_some(Payload {
                action: PayloadAction::OwnerHand,
                attacked: None,
            })
        }
        [
            Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: owner_inputs,
            },
            Operation::ResolveRegion {
                out: destination,
                kind: RegionKind::Hand,
                owner: Some(region_owner),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs,
            },
            Operation::Return,
        ] => {
            let [subject, controller] = program.parameters.as_slice() else {
                return None;
            };
            (subject.value_type == ValueType::Target
                && controller.value_type == ValueType::Player
                && owner_inputs.as_slice() == [*subject]
                && owner == region_owner
                && inputs.as_slice() == [*subject, *destination, *controller])
            .then_some(Payload {
                action: PayloadAction::OwnerHand,
                attacked: None,
            })
        }
        _ => None,
    }
}

fn destroy_action(operations: &[Operation], subject: vizier_rules::Register) -> Option<bool> {
    let [
        Operation::ConstBool {
            out: regeneration,
            value: regeneration_allowed,
        },
        operation,
    ] = operations
    else {
        return None;
    };
    (subject.value_type == ValueType::Target
        && regeneration.value_type == ValueType::Bool
        && action(
            operation,
            ActionKind::DestroyObject,
            &[subject, *regeneration],
        ))
    .then_some(*regeneration_allowed)
}
