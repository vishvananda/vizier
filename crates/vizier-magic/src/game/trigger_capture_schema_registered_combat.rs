#![forbid(clippy::wildcard_enum_match_arm)]
use super::distinct;
use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog, TriggerControllerScope,
    TriggerSubject,
};
use vizier_rules::{
    ActionKind, DurationKind, Operation, Program, ProgramKind, Register, ValueType,
};

pub(super) fn unblocked(
    ability: &AbilityDefinition,
    program: &Program,
    values: &[TypedValue],
) -> bool {
    let trigger = ability.trigger.as_ref().expect("checked trigger");
    if trigger.subject != TriggerSubject::CombatAttacker
        || trigger.step.is_some()
        || !matches!(
            trigger.controller_scope,
            TriggerControllerScope::Any | TriggerControllerScope::SourceController
        )
        || program.kind != ProgramKind::Resolution
    {
        return false;
    }
    let [
        prefix,
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [armed, subject, lifetime] = inputs.as_slice() else {
        return false;
    };
    if armed.value_type != ValueType::Ability
        || !program.parameters.contains(armed)
        || subject.value_type != ValueType::Target
        || duration.value_type != ValueType::Duration
        || lifetime != duration
        || !distinct(&[*armed, *subject, *duration])
    {
        return false;
    }
    match prefix {
        Operation::ValidateTarget { target, .. } => {
            program.parameters.as_slice() == [*target, *armed]
                && target == subject
                && repeated_attacker(values)
        }
        Operation::Capture { capture_tag, value } => {
            program.parameters.as_slice() == [*armed, *subject]
                && value == subject
                && program.captures.iter().any(|capture| {
                    capture.tag == *capture_tag && capture.value_type == ValueType::Target
                })
                && repeated_attacker(values)
        }
        Operation::AsTarget { out, input } => {
            program.parameters.as_slice() == [*armed, *input]
                && input.value_type == ValueType::Player
                && out == subject
                && distinct(&[*armed, *input, *subject, *duration])
                && matches!(values, [TypedValue::Object(_)])
        }
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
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
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }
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
        | Operation::Fail { .. } => false,
    }
}

fn repeated_attacker(values: &[TypedValue]) -> bool {
    matches!(values, [TypedValue::Object(attacker), TypedValue::Object(watched)]
        if attacker == watched)
}

pub(super) fn blocking(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    caller: &AbilityDefinition,
    program: &Program,
    values: &[TypedValue],
) -> bool {
    let trigger = ability.trigger.as_ref().expect("checked trigger");
    if !values.is_empty()
        || trigger.subject != TriggerSubject::Source
        || trigger.step.is_some()
        || !ability
            .active_zones
            .zones
            .contains(&AbilityZone::Battlefield)
        || caller.kind != AbilityKind::Spell
        || !super::super::super::delayed_destruction::delayed_source_applies_to_each_blocker(
            catalog, ability,
        )
        || program.kind != ProgramKind::Resolution
    {
        return false;
    }
    let [object, armed, player] = program.parameters.as_slice() else {
        return false;
    };
    let Some((prefix, tail)) = program.operations.split_last_chunk::<4>() else {
        return false;
    };
    let [
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::AsTarget { out: target, input },
        Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = tail
    else {
        return false;
    };
    object.value_type == ValueType::Object
        && armed.value_type == ValueType::Ability
        && player.value_type == ValueType::Player
        && duration.value_type == ValueType::Duration
        && target.value_type == ValueType::Target
        && input == object
        && inputs.as_slice() == [*armed, *target, *duration]
        && distinct(&[*object, *armed, *player, *target, *duration])
        && capture_free_prefix(prefix, &[*object, *armed, *player])
}

/// Public selection/tapping preparation writes no registration capture and
/// cannot replace the source, ability or controller parameters.
fn capture_free_prefix(operations: &[Operation], protected: &[Register]) -> bool {
    operations.iter().all(|operation| {
        let output = match operation {
            Operation::ConstInt { out, .. }
            | Operation::ConstBool { out, .. }
            | Operation::ResolveRegion { out, .. }
            | Operation::Select { out, .. }
            | Operation::SelectMatching { out, .. }
            | Operation::SelectEntering { out, .. }
            | Operation::CountMoves { out, .. }
            | Operation::AggregateObjects { out, .. }
            | Operation::AsTarget { out, .. } => *out,
            Operation::ForEach {
                item, operations, ..
            } => {
                return !protected.iter().any(|value| value.index == item.index)
                    && capture_free_prefix(operations, protected);
            }
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                continuation_slot: None,
                item_bound: 1,
                ..
            } => return true,
            Operation::ConstDuration { .. }
            | Operation::ConstScheduleBoundary { .. }
            | Operation::ConstEntryValueDomain { .. }
            | Operation::ConstVoteDomain { .. }
            | Operation::ConstCapturedRule { .. }
            | Operation::ConstCombatMembership { .. }
            | Operation::AsObjectSet { .. }
            | Operation::ConstSubtype { .. }
            | Operation::LoadCapture { .. }
            | Operation::Query { .. }
            | Operation::ValidateTarget { .. }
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
            | Operation::Simultaneous { .. }
            | Operation::Return
            | Operation::Fail { .. } => return false,
        };
        !protected.iter().any(|value| value.index == output.index)
    })
}
