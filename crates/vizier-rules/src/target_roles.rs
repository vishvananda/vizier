#![forbid(clippy::wildcard_enum_match_arm)]
//! The roles that target validation gives to the parameters of a program.
use std::collections::{BTreeMap, BTreeSet};

use crate::{Operation, Program, Register, SelectorKind, ValueType};

/// Whether the program validates the parameter as an announced target.
#[must_use]
pub fn is_validated_target(program: &Program, parameter: Register) -> bool {
    validates(&program.operations, parameter, false)
}

/// The group of targets that the program validates the parameter against.
#[must_use]
pub fn validated_target_spec(program: &Program, parameter: Register) -> Option<u32> {
    fn spec(operations: &[Operation], parameter: Register) -> Option<u32> {
        operations.iter().find_map(|operation| {
            if let Operation::ValidateTarget {
                target,
                target_spec,
            } = operation
            {
                (*target == parameter).then_some(*target_spec)
            } else if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                spec(then_operations, parameter).or_else(|| spec(else_operations, parameter))
            } else {
                None
            }
        })
    }
    spec(&program.operations, parameter)
}

/// Whether the program validates the parameter as its own source.
#[must_use]
pub fn is_controlled_source(program: &Program, parameter: Register) -> bool {
    validates(&program.operations, parameter, true)
}

fn validates(operations: &[Operation], parameter: Register, source_only: bool) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::ValidateTarget {
            target,
            target_spec,
        } => {
            *target == parameter
                && (!source_only
                    || matches!(
                        *target_spec,
                        crate::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC
                            | crate::LIVE_SOURCE_OBJECT_TARGET_SPEC
                    ))
        }
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => {
            validates(then_operations, parameter, source_only)
                || validates(else_operations, parameter, source_only)
        }
        Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
            validates(operations, parameter, source_only)
        }
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::ConstSubtype { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::LoadCapture { .. }
        | Operation::AsObjectSet { .. }
        | Operation::AsTarget { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::Query { .. }
        | Operation::Select { .. }
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::CountMoves { .. }
        | Operation::AggregateObjects { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ResolveRegion { .. }
        | Operation::CalculateCost { .. }
        | Operation::PayCost { .. }
        | Operation::Choose { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::CheckedDivide { .. }
        | Operation::ProposeEvent { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. }
        | Operation::ApplyAction { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::Fail { .. }
        | Operation::Return => false,
    })
}

/// The number of announced target slots that the program validates: one for
/// each parameter that it validates as a target, and one for each optional or
/// variable group that it reads.
#[must_use]
pub fn validated_target_slots(program: &Program) -> usize {
    let parameters = program
        .parameters
        .iter()
        .filter(|parameter| {
            matches!(parameter.value_type, ValueType::Player | ValueType::Target)
                && is_validated_target(program, **parameter)
                && !is_controlled_source(program, **parameter)
        })
        .count();
    let mut slots = Slots::default();
    slots.read(&program.operations);
    parameters + slots.groups.difference(&slots.scalar).count()
}

/// The target slots that a program names, by their announced position.
#[derive(Default)]
struct Slots {
    constants: BTreeMap<Register, i64>,
    scalar: BTreeSet<i64>,
    groups: BTreeSet<i64>,
}

impl Slots {
    /// One pass over the operations. A register is defined before its use.
    fn read(&mut self, operations: &[Operation]) {
        for operation in operations {
            if let Operation::ConstInt { out, value } = operation {
                self.constants.insert(*out, *value);
            } else if let Operation::ValidateTarget { target_spec, .. } = operation {
                self.scalar.insert(i64::from(*target_spec));
            } else if let Operation::Select {
                selector, inputs, ..
            } = operation
            {
                if *selector == SelectorKind::LegalTargetsInGroup {
                    let position = inputs
                        .get(1)
                        .and_then(|register| self.constants.get(register));
                    self.groups.extend(position.copied());
                } else if *selector == SelectorKind::LegalTargets {
                    // Only a sole slot is read without its position.
                    self.groups.insert(1);
                }
            }
            for block in crate::register_flow::blocks(operation) {
                self.read(block);
            }
        }
    }
}
