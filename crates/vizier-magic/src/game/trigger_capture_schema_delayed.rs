//! Native source watchers registered without any VM captures. Combat drops the
//! watched-object bookkeeping slot; source control loss retains that one object.
use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, AbilityZone, DefinitionCatalog,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{
    ActionKind, DurationKind, Operation, Program, ProgramKind, Register, ValueType,
};

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    if vizier_content_magic::aura_reanimation::linked_sacrifice(catalog, ability.id).is_some() {
        return matches!(values, [TypedValue::Object(_)]);
    }
    if vizier_content_magic::aura_reanimation::return_for_sacrifice(catalog, ability.id).is_some() {
        return matches!(values, [] | [TypedValue::Object(_)]);
    }
    if is_arrival_sacrifice(catalog, ability) {
        return arrival_captures(values);
    }
    let combat = trigger.event == TriggerEventKind::BecomesBlocking;
    if ability.kind != AbilityKind::Triggered
        || trigger.subject != TriggerSubject::Source
        || trigger.step.is_some()
        || !trigger.captures.is_empty()
        || !ability
            .active_zones
            .zones
            .contains(&AbilityZone::Battlefield)
        || !(if combat {
            (trigger.additional_events.is_empty() && values.is_empty())
                || (trigger.additional_events == [TriggerEventKind::BecomesBlocked]
                    && matches!(values, [TypedValue::Object(_)])
                    && vizier_content_magic::combat_pair_keyword::valid_linked(catalog, ability))
        } else {
            trigger.event == TriggerEventKind::ControllerChanged
                && trigger.additional_events.is_empty()
                && matches!(values, [TypedValue::Object(_)])
        })
        || ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_none()
    {
        return false;
    }
    let caller_role = match ability.link.map(|link| link.role) {
        Some(AbilityLinkRole::Pair) => AbilityLinkRole::LinkedReference,
        Some(vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE) if !combat => AbilityLinkRole::Pair,
        None
        | Some(
            AbilityLinkRole::Exiler
            | AbilityLinkRole::LinkedReference
            | AbilityLinkRole::Imprint
            | AbilityLinkRole::Custom(_),
        ) => return false,
    };
    let Some(caller) = catalog
        .linked_ability_with_role(ability.id, caller_role)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    let armed = catalog.linked_ability_pair(caller.id).or_else(|| {
        catalog
            .linked_ability_with_role(caller.id, vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE)
    });
    caller.owner == ability.owner
        && caller
            .link
            .zip(ability.link)
            .is_some_and(|(caller, payload)| {
                caller.group == payload.group && caller.role == caller_role
            })
        && armed == Some(ability.id)
        && caller
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| capture_free_registration(program, combat))
}

fn is_arrival_sacrifice(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    catalog.ability(ability.id) == Some(ability)
        && catalog
            .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
            .and_then(|source| {
                vizier_content_magic::damage_history_return::linked_sacrifice(catalog, source)
            })
            == Some(ability.id)
}

pub(in crate::game) fn arrival_captures<O: Ord, C>(values: &[TypedValue<O, C>]) -> bool {
    let mut unique = std::collections::BTreeSet::new();
    !values.is_empty()
        && values.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        && values
            .iter()
            .all(|value| matches!(value, TypedValue::Object(reference) if unique.insert(reference)))
}

/// Match the complete pinned producer, including the actual absence of Capture
/// operations. An unused capture declaration alone writes no VM capture.
fn capture_free_registration(program: &Program, combat: bool) -> bool {
    if !combat {
        return scheduled_return_and_watch(program);
    }
    if program.kind != ProgramKind::TriggerResolution {
        return false;
    }
    match (program.parameters.as_slice(), program.operations.as_slice()) {
        (
            [object, ability],
            [
                Operation::ConstDuration {
                    out: duration,
                    value: DurationKind::UntilEndOfCombat,
                },
                Operation::AsTarget { out: target, input },
                Operation::ApplyAction {
                    kind: ActionKind::CreateDelayedTriggeredAbility,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        ) => {
            object.value_type == ValueType::Object
                && ability.value_type == ValueType::Ability
                && duration.value_type == ValueType::Duration
                && target.value_type == ValueType::Target
                && input == object
                && inputs.as_slice() == [*ability, *target, *duration]
                && distinct(&[*object, *ability, *duration, *target])
        }
        _ => false,
    }
}

pub(in crate::game) fn scheduled_return_and_watch(program: &Program) -> bool {
    static CANONICAL: std::sync::OnceLock<Program> = std::sync::OnceLock::new();
    program
        == CANONICAL.get_or_init(
            vizier_content_magic::zone_change_return::scheduled_battlefield_with_control_loss,
        )
}

fn distinct(registers: &[Register]) -> bool {
    registers
        .iter()
        .map(|register| register.index)
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        == registers.len()
}
