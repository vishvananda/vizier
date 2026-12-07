//! Admission of the linked first-draw reveal trigger, independent of card identity.
use crate::{
    AbilityDefinition, AbilityOwner, AbilityZone, DefinitionCatalog, TriggerEventKind,
    TriggerSubject,
};
use vizier_rules::{ActionKind, Operation};
pub(super) fn valid(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let Some(trigger) = ability.trigger.as_ref() else {
        return true;
    };
    if trigger.event != TriggerEventKind::MiracleRevealed {
        return true;
    }
    let AbilityOwner::Face(face) = ability.owner else {
        return false;
    };
    trigger.subject == TriggerSubject::Source && trigger.additional_events.is_empty()
        && trigger.from_zone.is_none() && trigger.to_zone.is_none() && trigger.captures.is_empty()
        && ability.active_zones.zones == [AbilityZone::Hand] && ability.targets.is_empty()
        && catalog.face(face).and_then(|face| face.miracle_cost).and_then(|cost| catalog.cost(cost)).is_some()
        && ability.programs.resolution.and_then(|id| catalog.program(id)).is_some_and(|program| matches!(program.operations.as_slice(),
            [Operation::ApplyAction { kind: ActionKind::MiracleChoice, inputs, continuation_slot: Some(0), item_bound: 1 }, Operation::Return] if inputs.is_empty()))
}
