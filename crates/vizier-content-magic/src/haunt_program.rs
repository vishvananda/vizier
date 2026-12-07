//! CR 702.55's canonical keyword program. The object is the captured graveyard
//! successor, never the departed source or a later incarnation of the card.
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

#[must_use]
pub fn program() -> Program {
    let card = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![card, target],
        captures: vec![],
        required_capabilities: [
            Capability::TargetValidation,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::Haunt),
        ]
        .into(),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::Haunt,
                inputs: vec![card, target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog, TriggerCapture,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerObservationCondition,
    TriggerSubject,
};

fn trigger(keyword: bool, entry: bool) -> TriggerDefinition {
    TriggerDefinition {
        event: TriggerEventKind::ZoneChange,
        additional_events: vec![],
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: (!keyword && !entry).then_some(AbilityZone::Battlefield),
        to_zone: Some(if entry {
            AbilityZone::Battlefield
        } else {
            AbilityZone::Graveyard
        }),
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: if keyword || entry {
            TriggerSubject::Source
        } else {
            TriggerSubject::Any
        },
        captures: if keyword {
            vec![TriggerCapture::ZoneChangeSuccessor]
        } else {
            vec![]
        },
        observation_condition: (!keyword && !entry)
            .then_some(TriggerObservationCondition::HauntedCreatureDies),
    }
}

pub(crate) fn valid_contract(ability: &AbilityDefinition, keyword: bool, entry: bool) -> bool {
    let zones = if keyword {
        vec![AbilityZone::Battlefield, AbilityZone::Stack]
    } else if entry {
        vec![AbilityZone::Battlefield]
    } else {
        vec![AbilityZone::Exile]
    };
    ability.kind == AbilityKind::Triggered
        && ability.active_zones.zones == zones
        && ability.trigger.as_deref() == Some(&trigger(keyword, entry))
        && ability.activation.is_none()
        && ability.mode_choice.is_none()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_number_choice.is_none()
        && ability.captures.is_empty()
}

#[must_use]
pub fn valid_keyword(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let Some(creature) = catalog.registries.card_types.id_for("Creature") else {
        return false;
    };
    valid_contract(ability, true, false)
        && ability.targets
            == [crate::TargetGroupDefinition {
                maximum_source_counter: None,
                minimum: 1,
                maximum: 1,
                predicate: crate::TargetPredicate::PermanentTypes(vec![creature]),
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }]
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            == Some(&program())
}
