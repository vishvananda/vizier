//! Conservative effect isolation for verified programs (nesting is at most 64).

use crate::{ActionKind, Operation};

/// Count action sites along a path, saturating at two. Unknown/native effects
/// and non-action effects deny isolation; mutually exclusive branches take the
/// maximum. This does not evaluate conditions or execute any rule instruction.
/// A `record` states a fact beside the effect and is not counted.
pub(super) fn action_bound(operations: &[Operation], record: Option<ActionKind>) -> Option<u8> {
    operations.iter().try_fold(0_u8, |count, operation| {
        Some(
            count
                .saturating_add(operation_bound(operation, record)?)
                .min(2),
        )
    })
}

fn operation_bound(operation: &Operation, record: Option<ActionKind>) -> Option<u8> {
    match operation {
        Operation::ApplyAction { kind, .. } => Some(u8::from(
            !kind.is_resolving_spell_exit() && Some(*kind) != record,
        )),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => {
            Some(action_bound(then_operations, record)?.max(action_bound(else_operations, record)?))
        }
        Operation::ForEach {
            maximum,
            operations,
            ..
        } => Some(
            action_bound(operations, record)?
                .saturating_mul(u8::try_from((*maximum).min(2)).ok()?)
                .min(2),
        ),
        Operation::Simultaneous { operations, .. } => action_bound(operations, record),
        Operation::Choose { .. }
        | Operation::PayCost { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. } => None,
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
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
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
        | Operation::Return
        | Operation::Fail { .. } => Some(0),
    }
}
