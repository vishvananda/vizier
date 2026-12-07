//! Checked producer and payload for an end-of-turn, one-shot spell-copy schedule.
use vizier_rules::{ActionKind, DurationKind, Operation, Program, ProgramKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilityLink, AbilityLinkRole, AbilityZone, DefinitionCatalog,
    TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

fn payload_program(program: &Program) -> bool {
    let [observed] = program.parameters.as_slice() else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && observed.value_type == ValueType::Object
        && program.captures.is_empty()
        && matches!(
            program.operations.as_slice(),
            [
                Operation::ConstInt { out: count, value: 1 },
                Operation::ApplyAction {
                    kind: ActionKind::CopyStackObject, inputs,
                    continuation_slot: Some(0), item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ] if inputs.as_slice() == [*observed, *count]
        )
}

/// Identifies the delayed copy payload whose registration needs the paired
/// producer proof. Other cast triggers, including casualty, use their own owner.
#[must_use]
pub fn is_payload(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability.kind == AbilityKind::Triggered
        && ability
            .link
            .is_some_and(|link| link.role == AbilityLinkRole::Pair)
        && ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.event == TriggerEventKind::SpellCast)
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(payload_program)
}

/// Classifies the schedule from its verified paired definitions and programs.
/// Runtime observation, public root admission and rendering share this contract.
#[must_use]
pub fn paired_producer<'a>(
    catalog: &'a DefinitionCatalog,
    payload: &AbilityDefinition,
) -> Option<&'a AbilityDefinition> {
    if !is_payload(catalog, payload)
        || payload.active_zones.zones != [AbilityZone::Battlefield]
        || !ordinary(payload)
    {
        return None;
    }
    let trigger = payload.trigger.as_ref()?;
    let TargetPredicate::SpellTypes(types) = trigger.object_filter.as_ref()? else {
        return None;
    };
    if types.as_slice()
        != [
            catalog.registries.card_types.id_for("Instant")?,
            catalog.registries.card_types.id_for("Sorcery")?,
        ]
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.step.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
    {
        return None;
    }
    let source_link = AbilityLink {
        group: payload.link?.group,
        role: AbilityLinkRole::LinkedReference,
    };
    let source = catalog
        .intrinsic_abilities(payload.owner)?
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .find(|source| source.link == Some(source_link))?;
    (source.kind == AbilityKind::Spell
        && source.owner == payload.owner
        && source.trigger.is_none()
        && ordinary(source)
        && catalog.linked_ability_pair(source.id) == Some(payload.id)
        && catalog
            .program(source.programs.resolution?)
            .and_then(crate::scheduled_spell_cast_duration)
            == Some(DurationKind::UntilEndOfTurn))
    .then_some(source)
}

fn ordinary(ability: &AbilityDefinition) -> bool {
    ability.activation.is_none()
        && ability.targets.is_empty()
        && ability.mode_choice.is_none()
        && ability.captures.is_empty()
        && ability.resolution_objects.is_empty()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_number_choice.is_none()
        && ability.resolution_subgame.is_none()
}
