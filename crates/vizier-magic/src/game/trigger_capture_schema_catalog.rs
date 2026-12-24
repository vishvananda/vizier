#![forbid(clippy::wildcard_enum_match_arm)]
//! Public reference payloads copied by a pinned catalog-event registration.
//! Scalar values, choices, queries and unknown register writes receive no grant.
#[path = "trigger_capture_schema_catalog_reference.rs"]
mod reference;
use std::collections::{BTreeMap, BTreeSet};

use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, DefinitionCatalog, TriggerEventKind,
    TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, ValueType};

#[derive(Clone, Copy)]
enum Reference {
    Object,
    Player,
    Target,
}

impl Reference {
    fn matches(self, value: &TypedValue) -> bool {
        matches!(
            (self, value),
            (Self::Object | Self::Target, TypedValue::Object(_))
                | (Self::Player | Self::Target, TypedValue::Player(_))
        )
    }
}

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    if ability.kind != AbilityKind::Triggered
        || !ability
            .link
            .is_some_and(|link| link.role == AbilityLinkRole::Pair)
        || trigger.subject != TriggerSubject::Any
        || trigger.step.is_some()
        || !trigger.captures.is_empty()
        || !matches!(
            trigger.event,
            TriggerEventKind::ZoneChange | TriggerEventKind::ControllerChanged
        )
        || !(trigger.additional_events.is_empty()
            || (trigger.event == TriggerEventKind::ZoneChange
                && trigger.additional_events == [TriggerEventKind::BecomesUntapped]))
        || ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_none()
    {
        return false;
    }
    let Some(source) = catalog
        .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    source.owner == ability.owner
        && source
            .link
            .zip(ability.link)
            .is_some_and(|(source, payload)| source.group == payload.group)
        && catalog.linked_ability_pair(source.id) == Some(ability.id)
        && source
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| public_payload(program, values))
}

fn public_payload(program: &Program, values: &[TypedValue]) -> bool {
    if program.kind != ProgramKind::Resolution {
        return false;
    }
    let mut parameters = BTreeSet::new();
    let mut references = BTreeMap::new();
    let mut durations = BTreeSet::new();
    let mut captures = BTreeMap::new();
    let mut registered = false;
    for parameter in &program.parameters {
        if !parameters.insert(parameter.index) {
            return false;
        }
        let reference = match parameter.value_type {
            ValueType::Object => Reference::Object,
            ValueType::Player => Reference::Player,
            ValueType::Target => Reference::Target,
            ValueType::Bool
            | ValueType::Int
            | ValueType::ObjectSet
            | ValueType::Region
            | ValueType::Definition
            | ValueType::Ability
            | ValueType::TargetSet
            | ValueType::Cost
            | ValueType::Payment
            | ValueType::Characteristics
            | ValueType::Duration
            | ValueType::ScheduleBoundary
            | ValueType::EventProposal
            | ValueType::EventSet
            | ValueType::DecisionOptionSet
            | ValueType::Visibility
            | ValueType::Unit
            | ValueType::PlayerSet
            | ValueType::Subtype
            | ValueType::DamageResult
            | ValueType::VoteDomain
            | ValueType::EntryValueDomain
            | ValueType::CapturedRule
            | ValueType::CombatMembership
            | ValueType::CardName
            | ValueType::Color
            | ValueType::CounterKind
            | ValueType::BasicLandType => continue,
        };
        references.insert(parameter.index, (parameter.value_type, reference));
    }
    for (index, operation) in program.operations.iter().enumerate() {
        match operation {
            Operation::ConstDuration { out, .. } if out.value_type == ValueType::Duration => {
                references.remove(&out.index);
                durations.insert(out.index);
            }
            Operation::ConstInt { out, .. }
            | Operation::ConstBool { out, .. }
            | Operation::ConstCapturedRule { out, .. } => {
                references.remove(&out.index);
                durations.remove(&out.index);
            }
            Operation::AsTarget { out, input } if out.value_type == ValueType::Target => {
                let Some(reference) =
                    reference::as_target(input.value_type, references.get(&input.index))
                else {
                    return false;
                };
                durations.remove(&out.index);
                references.insert(out.index, (ValueType::Target, reference));
            }
            Operation::Capture { capture_tag, value }
                if !registered
                    && matches!(value.value_type, ValueType::Object | ValueType::Target)
                    && program.captures.iter().any(|capture| {
                        capture.tag == *capture_tag && capture.value_type == value.value_type
                    }) =>
            {
                let Some((value_type, reference)) = references.get(&value.index).copied() else {
                    return false;
                };
                if value_type != value.value_type {
                    return false;
                }
                captures.insert(*capture_tag, reference);
            }
            Operation::ApplyAction {
                kind: ActionKind::CreateDelayedTriggeredAbility,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            } => {
                let [ability, subject, duration] = inputs.as_slice() else {
                    return false;
                };
                if ability.value_type != ValueType::Ability
                    || !program.parameters.contains(ability)
                    || subject.value_type != ValueType::Target
                    || !matches!(
                        references.get(&subject.index),
                        Some((ValueType::Target, Reference::Object | Reference::Target))
                    )
                    || duration.value_type != ValueType::Duration
                    || !durations.contains(&duration.index)
                    || captures.is_empty()
                    || captures.len() != values.len()
                    || !captures
                        .values()
                        .zip(values)
                        .all(|(reference, value)| reference.matches(value))
                {
                    return false;
                }
                registered = true;
            }
            // A tap proposal reads a known public subject and writes no
            // register. The later registration still needs its own complete
            // reference and capture proof.
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::TapState,
                inputs,
            } if !registered
                && matches!(inputs.as_slice(), [target, tapped]
                if tapped.value_type == ValueType::Bool
                    && target.value_type == ValueType::Target
                    && matches!(references.get(&target.index),
                        Some((ValueType::Target, Reference::Object | Reference::Target)))) => {}
            Operation::ValidateTarget { .. }
            | Operation::ApplyAction {
                kind:
                    ActionKind::CreateContinuousEffect
                    | ActionKind::CreateRuleEffect
                    | ActionKind::SetObjectTapped,
                continuation_slot: None,
                item_bound: 1,
                ..
            } => {}
            Operation::Return if index.checked_add(1) == Some(program.operations.len()) => {
                return registered;
            }
            Operation::ConstDuration { .. }
            | Operation::ConstScheduleBoundary { .. }
            | Operation::ConstEntryValueDomain { .. }
            | Operation::ConstVoteDomain { .. }
            | Operation::ConstCombatMembership { .. }
            | Operation::AsObjectSet { .. }
            | Operation::ConstSubtype { .. }
            | Operation::LoadCapture { .. }
            | Operation::Query { .. }
            | Operation::ResolveRegion { .. }
            | Operation::Select { .. }
            | Operation::SelectMatching { .. }
            | Operation::SelectEntering { .. }
            | Operation::CountMoves { .. }
            | Operation::AggregateObjects { .. }
            | Operation::CalculateCost { .. }
            | Operation::PayCost { .. }
            | Operation::ChooseOutsideCard { .. }
            | Operation::Choose { .. }
            | Operation::Capture { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CompareInt { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CheckedNegate { .. }
            | Operation::IntegerFunction { .. }
            | Operation::CheckedMultiply { .. }
            | Operation::AsTarget { .. }
            | Operation::ProposeEvent { .. }
            | Operation::ProposeEventWithResult { .. }
            | Operation::ProposeZoneMoveThen { .. }
            | Operation::ReplaceDamage { .. }
            | Operation::NativeCall { .. }
            | Operation::ApplyAction { .. }
            | Operation::EmitContribution { .. }
            | Operation::EmitSpellCostAdjustment { .. }
            | Operation::ChangeSpell { .. }
            | Operation::EmitPlayPermission { .. }
            | Operation::EmitProtection { .. }
            | Operation::EmitProhibition { .. }
            | Operation::EmitGraveyardExile { .. }
            | Operation::EmitDamageRule { .. }
            | Operation::EmitRestriction { .. }
            | Operation::If { .. }
            | Operation::ForEach { .. }
            | Operation::Simultaneous { .. }
            | Operation::Return
            | Operation::Fail { .. } => return false,
        }
    }
    false
}
