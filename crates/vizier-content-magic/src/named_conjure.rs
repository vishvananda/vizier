//! One printed card created into the resolving ability controller's hand.

use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, CardDefId, DefinitionCatalog, FaceDefinition,
    Layout, SourceTapCondition, TargetPredicate, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerEventKind, TriggerStep,
    TriggerSubject, ZoneChangeReasonFilter,
};

pub(crate) enum PublicTrigger {
    Entry,
    EntryOrAttack,
    ControllerUpkeep,
    CombatDamageToPlayer,
}

pub(crate) fn public_trigger(ability: &AbilityDefinition) -> Option<PublicTrigger> {
    let trigger = ability.trigger.as_ref()?;
    if ability.active_zones.zones != [AbilityZone::Battlefield]
        || trigger.from_zone.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.exclude_source
        || trigger.condition_program.is_some()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.captures.is_empty()
    {
        return None;
    }
    if trigger.event == TriggerEventKind::StepOrPhase {
        return (trigger.step == Some(TriggerStep::Upkeep)
            && trigger.subject == TriggerSubject::Any
            && trigger.controller_scope == TriggerControllerScope::SourceController
            && trigger.to_zone.is_none()
            && trigger.object_filter.is_none()
            && trigger.additional_events.is_empty())
        .then_some(PublicTrigger::ControllerUpkeep);
    }
    if trigger.step.is_some() || trigger.controller_scope != TriggerControllerScope::Any {
        return None;
    }
    if trigger.event == TriggerEventKind::Damage {
        return (trigger.subject == TriggerSubject::SourceCombatDamage
            && trigger.object_filter == Some(TargetPredicate::Player)
            && trigger.to_zone.is_none()
            && trigger.additional_events.is_empty())
        .then_some(PublicTrigger::CombatDamageToPlayer);
    }
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.subject != TriggerSubject::Source
        || trigger.object_filter.is_some()
    {
        return None;
    }
    match trigger.additional_events.as_slice() {
        [] => Some(PublicTrigger::Entry),
        [TriggerEventKind::AttackersDeclared] => Some(PublicTrigger::EntryOrAttack),
        _ => None,
    }
}

/// Resolve the ordinary printed, single-face definition supported by the first
/// fixed-name Conjure action.
#[must_use]
pub fn default_face(catalog: &DefinitionCatalog, definition: CardDefId) -> Option<&FaceDefinition> {
    let card = catalog.card(definition)?;
    let face = catalog.face(card.default_face)?;
    (card.local_id.is_none()
        && card.layout == Layout::Normal
        && card.faces.as_slice() == [face.id]
        && face.card == definition)
        .then_some(face)
}

/// The verifier can bind both operands directly to the trigger's own context.
#[must_use]
pub fn trigger_program() -> Program {
    let controller = Register::new(0, ValueType::Player);
    let ability = Register::new(1, ValueType::Ability);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![controller, ability],
        captures: vec![],
        required_capabilities: [Capability::CoreAction(ActionKind::ConjureNamedCardToHand)].into(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ConjureNamedCardToHand,
                inputs: vec![controller, ability],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn valid_binding(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id));
    match ability.named_conjure_definition {
        Some(id) => {
            default_face(catalog, id).is_some()
                && ability.kind == AbilityKind::Triggered
                && public_trigger(ability).is_some()
                && ability.targets.is_empty()
                && program == Some(&trigger_program())
        }
        None => program.is_none_or(|program| {
            !program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::ConjureNamedCardToHand,
                        ..
                    }
                )
            })
        }),
    }
}
