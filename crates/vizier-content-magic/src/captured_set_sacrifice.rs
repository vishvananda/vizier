//! Sacrifice the current battlefield incarnations recorded by a state trigger.

use crate::{
    AbilityDefinition, DefinitionCatalog, PermanentSetQuantifier, TriggerEventKind,
    TriggerObservationCondition,
};
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, Register,
    ValueType,
};

#[must_use]
pub fn program() -> Program {
    let members = Register::new(0, ValueType::ObjectSet);
    let kind = ActionKind::BatchSacrifice;
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![members],
        captures: Vec::new(),
        required_capabilities: [Capability::CoreAction(kind), Capability::ZoneMoveProposal].into(),
        operations: vec![
            Operation::ApplyAction {
                kind,
                inputs: vec![members],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn is_ability(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == TriggerEventKind::StateTrigger
            && trigger.additional_events.is_empty()
            && trigger.captures.is_empty()
            && matches!(
                &trigger.observation_condition,
                Some(TriggerObservationCondition::PermanentSet(condition))
                    if !condition.negated
                        && condition.quantifier == PermanentSetQuantifier::AnyPermanent
                        && condition.predicate.attached_basic_land_type.is_none()
            )
    }) && ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        == Some(&program())
}
