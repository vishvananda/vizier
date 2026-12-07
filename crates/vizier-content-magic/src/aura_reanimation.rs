//! Return the exact graveyard creature and arm a departure effect for its arrival.

use crate::{
    AbilityDefId, AbilityKind, AbilityLinkRole, AbilityZone, DefinitionCatalog,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

#[must_use]
pub fn return_program(tapped: bool) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let controller = Register::new(1, ValueType::Player);
    let tapped_input = Register::new(2, ValueType::Bool);
    let action = ActionKind::BindReanimatedAura;
    program(
        vec![ability, controller],
        [
            Capability::StateQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(action),
        ],
        vec![
            Operation::ConstBool {
                out: tapped_input,
                value: tapped,
            },
            apply(action, vec![ability, controller, tapped_input]),
            Operation::Return,
        ],
    )
}

/// Decode a complete return program, including its initial tap state.
#[must_use]
pub fn enters_tapped(program: &Program) -> Option<bool> {
    let [
        Operation::ConstBool { value, .. },
        Operation::ApplyAction {
            kind: ActionKind::BindReanimatedAura,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (*program == return_program(*value)).then_some(*value)
}

#[must_use]
pub fn sacrifice_program() -> Program {
    let arrivals = Register::new(0, ValueType::ObjectSet);
    let action = ActionKind::BatchSacrifice;
    program(
        vec![arrivals],
        [Capability::ZoneMoveProposal, Capability::CoreAction(action)],
        vec![apply(action, vec![arrivals]), Operation::Return],
    )
}

/// The nonintrinsic departure ability armed by this exact return program.
#[must_use]
pub fn linked_sacrifice(
    catalog: &DefinitionCatalog,
    return_ability: AbilityDefId,
) -> Option<AbilityDefId> {
    let source = catalog.ability(return_ability)?;
    let link = source.link?;
    let entry = source.trigger.as_ref()?;
    if link.role != AbilityLinkRole::LinkedReference
        || source.kind != AbilityKind::Triggered
        || source.active_zones.zones != [AbilityZone::Battlefield]
        || !source.targets.is_empty()
        || entry.event != TriggerEventKind::ZoneChange
        || entry.subject != TriggerSubject::Source
        || entry.from_zone.is_some()
        || entry.to_zone != Some(AbilityZone::Battlefield)
        || !entry.additional_events.is_empty()
        || !entry.captures.is_empty()
        || enters_tapped(catalog.program(source.programs.resolution?)?).is_none()
    {
        return None;
    }
    let target = catalog.ability(catalog.linked_ability_pair(return_ability)?)?;
    let target_link = target.link?;
    let trigger = target.trigger.as_ref()?;
    (target.kind == AbilityKind::Triggered
        && target.owner == source.owner
        && target.active_zones.zones == [AbilityZone::Battlefield]
        && target.targets.is_empty()
        && target_link.role == AbilityLinkRole::Pair
        && target_link.group == link.group
        && trigger.event == TriggerEventKind::ZoneChange
        && trigger.controller_scope == TriggerControllerScope::Any
        && trigger.subject == TriggerSubject::Any
        && trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone == Some(AbilityZone::Any)
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty()
        && trigger.object_filter.is_none()
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && catalog.program(target.programs.resolution?)? == &sacrifice_program())
        .then_some(target.id)
}

/// Check a delayed departure's paired return program.
#[must_use]
pub fn return_for_sacrifice(
    catalog: &DefinitionCatalog,
    departure: AbilityDefId,
) -> Option<AbilityDefId> {
    let source = catalog.linked_ability_with_role(departure, AbilityLinkRole::LinkedReference)?;
    (linked_sacrifice(catalog, source)? == departure).then_some(source)
}

fn program<const N: usize>(
    parameters: Vec<Register>,
    required_capabilities: [Capability; N],
    operations: Vec<Operation>,
) -> Program {
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from(required_capabilities),
        operations,
    }
}

fn apply(kind: ActionKind, inputs: Vec<Register>) -> Operation {
    Operation::ApplyAction {
        kind,
        inputs,
        continuation_slot: None,
        item_bound: 1,
    }
}
