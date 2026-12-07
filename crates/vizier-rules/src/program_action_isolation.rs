//! Conservative effect isolation for verified programs (nesting is at most 64).

use crate::Operation;

/// Count action sites along a path, saturating at two. Unknown/native effects
/// and non-action effects deny isolation; mutually exclusive branches take the
/// maximum. This does not evaluate conditions or execute any rule instruction.
pub(super) fn action_bound(operations: &[Operation]) -> Option<u8> {
    operations.iter().try_fold(0_u8, |count, operation| {
        Some(count.saturating_add(operation_bound(operation)?).min(2))
    })
}

fn operation_bound(operation: &Operation) -> Option<u8> {
    match operation {
        Operation::ApplyAction { .. } => Some(1),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => Some(action_bound(then_operations)?.max(action_bound(else_operations)?)),
        Operation::ForEach {
            maximum,
            operations,
            ..
        } => Some(
            action_bound(operations)?
                .saturating_mul(u8::try_from((*maximum).min(2)).ok()?)
                .min(2),
        ),
        Operation::Simultaneous { operations, .. } => action_bound(operations),
        Operation::Choose { .. }
        | Operation::PayCost { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::EmitContribution { .. }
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
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::AsTarget { .. }
        | Operation::Return
        | Operation::Fail { .. } => Some(0),
    }
}
