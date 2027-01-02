//! Public constants retained by a linear, pinned scheduling producer. A value
//! computed from a query or decision receives no constant-capture grant.
use std::collections::BTreeMap;

use crate::game::evaluator::{RuntimeValue, literal_value};
use crate::state::TypedValue;
use vizier_rules::{
    ActionKind, DurationPlayer, Operation, Program, ScheduleBoundaryKind, ValueType,
};

enum Capture {
    Object,
    Player,
    Target,
    Integer(i64),
}

impl Capture {
    fn matches<O, C>(&self, value: &TypedValue<O, C>) -> bool {
        match (self, value) {
            (Self::Object | Self::Target, TypedValue::Object(_))
            | (Self::Player | Self::Target, TypedValue::Player(_)) => true,
            (Self::Integer(expected), TypedValue::Integer(actual)) => *expected == actual.get(),
            _ => false,
        }
    }
}

pub(in crate::game) fn boundary<O, C>(
    program: &Program,
    values: &[TypedValue<O, C>],
) -> Option<ScheduleBoundaryKind> {
    values
        .iter()
        .any(|value| matches!(value, TypedValue::Integer(_) | TypedValue::BasicLandType(_)))
        .then(|| retained_boundary(program, values))
        .flatten()
}

/// Reference-only and empty schedules prove their actual writes without
/// receiving the scalar disclosure grant owned by boundary.
pub(in crate::game) fn retained_boundary<O, C>(
    program: &Program,
    values: &[TypedValue<O, C>],
) -> Option<ScheduleBoundaryKind> {
    written_boundary(program, values, false)
}

/// The boundary whose producer wrote the values of a fired ability. The
/// player who only gated the waiting registration is not among them.
pub(in crate::game) fn fired_boundary<O, C>(
    program: &Program,
    values: &[TypedValue<O, C>],
) -> Option<ScheduleBoundaryKind> {
    written_boundary(program, values, true)
}

fn written_boundary<O, C>(
    program: &Program,
    values: &[TypedValue<O, C>],
    fired: bool,
) -> Option<ScheduleBoundaryKind> {
    if let Some(boundary) = super::chosen_pump::boundary(program, values) {
        return Some(boundary);
    }
    if values.is_empty()
        && let Some(boundary) = uncaptured_boundary(program)
    {
        return Some(boundary);
    }
    if matches!(
        values,
        [TypedValue::Integer(tag), TypedValue::Object(_)]
            if vizier_content_magic::LandType::from_runtime_tag(tag.get()).is_some()
    ) && let Some(boundary) = vizier_content_magic::scheduled_land_type_choice_boundary(program)
    {
        return Some(boundary);
    }
    let mut integers = BTreeMap::new();
    let mut boundaries = BTreeMap::new();
    let mut captures = BTreeMap::new();
    for (index, operation) in program.operations.iter().enumerate() {
        match operation {
            Operation::ConstInt { .. } | Operation::ConstScheduleBoundary { .. } => {
                record_literal(operation, &mut integers, &mut boundaries)?;
            }
            Operation::ConstDuration { out, .. }
            | Operation::ConstBool { out, .. }
            | Operation::ConstCapturedRule { out, .. }
            | Operation::AsTarget { out, .. } => {
                integers.remove(&out.index);
                boundaries.remove(&out.index);
            }
            // The owner or the controller of an object is public, and a player
            // is no scalar that a constant could stand for.
            Operation::Query { out, .. } if out.value_type == ValueType::Player => {
                integers.remove(&out.index);
                boundaries.remove(&out.index);
            }
            Operation::Capture { capture_tag, value } => {
                if !program.captures.iter().any(|capture| {
                    capture.tag == *capture_tag && capture.value_type == value.value_type
                }) {
                    return None;
                }
                let capture = match value.value_type {
                    ValueType::Object => Capture::Object,
                    ValueType::Player => Capture::Player,
                    ValueType::Target => Capture::Target,
                    ValueType::Int => Capture::Integer(*integers.get(&value.index)?),
                    ValueType::Bool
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
                    | ValueType::BasicLandType => return None,
                };
                captures.insert(*capture_tag, capture);
            }
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            } => {
                let [ability, boundary] = inputs.as_slice() else {
                    return None;
                };
                if index.checked_add(2) != Some(program.operations.len())
                    || !matches!(program.operations.last(), Some(Operation::Return))
                    || ability.value_type != ValueType::Ability
                    || !program.parameters.contains(ability)
                    || boundary.value_type != ValueType::ScheduleBoundary
                {
                    return None;
                }
                let boundary = boundaries.get(&boundary.index).copied()?;
                if boundary.player == Some(DurationPlayer::PermittedPlayer) {
                    let gate = captures.get(&vizier_rules::SCHEDULED_TURN_PLAYER_CAPTURE)?;
                    if !matches!(gate, Capture::Target) {
                        return None;
                    }
                    if fired {
                        captures.remove(&vizier_rules::SCHEDULED_TURN_PLAYER_CAPTURE);
                    }
                }
                if captures.len() != values.len()
                    || !captures
                        .values()
                        .zip(values)
                        .all(|(capture, value)| capture.matches(value))
                {
                    return None;
                }
                return Some(boundary);
            }
            Operation::ValidateTarget { .. }
            | Operation::ApplyAction {
                kind:
                    ActionKind::CreateContinuousEffect
                    | ActionKind::CreateRuleEffect
                    | ActionKind::AddValidatedResource,
                continuation_slot: None,
                item_bound: 1,
                ..
            } => {}
            // Unknown writes, queries, choices and nested control flow cannot
            // establish a literal public capture by this producer contract.
            Operation::ConstEntryValueDomain { .. }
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
            | Operation::Fail { .. } => return None,
        }
    }
    None
}

/// A schedule that keeps nothing discloses nothing, so the other instructions
/// of its producer need no proof: only the boundary that its last one names.
fn uncaptured_boundary(program: &Program) -> Option<ScheduleBoundaryKind> {
    let [
        ..,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [ability, boundary] = inputs.as_slice() else {
        return None;
    };
    // A capture of the producer can belong to its continuous effect alone, so
    // the captures of the producer prove nothing about the empty payload.
    if ability.value_type != ValueType::Ability || !program.parameters.contains(ability) {
        return None;
    }
    program.operations.iter().find_map(|operation| {
        if let Operation::ConstScheduleBoundary { out, value } = operation
            && out == boundary
        {
            Some(*value)
        } else {
            None
        }
    })
}

fn record_literal(
    operation: &Operation,
    integers: &mut BTreeMap<u16, i64>,
    boundaries: &mut BTreeMap<u16, ScheduleBoundaryKind>,
) -> Option<()> {
    let (out, value) = literal_value(operation)?;
    integers.remove(&out.index);
    boundaries.remove(&out.index);
    match (out.value_type, value) {
        (ValueType::Int, RuntimeValue::Int(value)) => {
            integers.insert(out.index, value);
        }
        (ValueType::ScheduleBoundary, RuntimeValue::ScheduleBoundary(value)) => {
            boundaries.insert(out.index, value);
        }
        (
            ValueType::Bool
            | ValueType::Int
            | ValueType::Player
            | ValueType::Object
            | ValueType::ObjectSet
            | ValueType::Region
            | ValueType::Definition
            | ValueType::Ability
            | ValueType::Target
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
            | ValueType::BasicLandType,
            RuntimeValue::Bool(_)
            | RuntimeValue::CardName(_)
            | RuntimeValue::Color(_)
            | RuntimeValue::BasicLandType(_)
            | RuntimeValue::CounterKindOptions(_)
            | RuntimeValue::CounterKind(_)
            | RuntimeValue::DecisionOptions(_)
            | RuntimeValue::PendingChoice(_)
            | RuntimeValue::Int(_)
            | RuntimeValue::Player(_)
            | RuntimeValue::Ability(_)
            | RuntimeValue::Object(_)
            | RuntimeValue::Region(_)
            | RuntimeValue::TokenDefinition(_)
            | RuntimeValue::Duration(_)
            | RuntimeValue::ScheduleBoundary(_)
            | RuntimeValue::VoteDomain(_)
            | RuntimeValue::EntryValueDomain(_)
            | RuntimeValue::CapturedRule(_)
            | RuntimeValue::CombatMembership(_)
            | RuntimeValue::Target(_)
            | RuntimeValue::TargetSet(_)
            | RuntimeValue::ObjectSet(_)
            | RuntimeValue::PlayerSet(_)
            | RuntimeValue::Subtype(_)
            | RuntimeValue::CreatureTypes(_)
            | RuntimeValue::PlayerColors(_)
            | RuntimeValue::CreatureType(_)
            | RuntimeValue::DamageResult(_)
            | RuntimeValue::ResolvedDamage(_),
        ) => return None,
    }
    Some(())
}
