//! Which objects the first change of a body moves.

use std::collections::BTreeSet;

use vizier_rules::{ActionKind, Operation, ProposalKind};

/// Whether the first operation that changes something moves an object that one
/// of `names` holds. `names` collects the registers that a read takes from
/// them. `None` is a list that changes nothing.
pub(super) fn first_change(operations: &[Operation], names: &mut BTreeSet<u16>) -> Option<bool> {
    for operation in operations {
        match operation {
            Operation::Query { out, inputs, .. } => {
                if inputs.iter().any(|input| names.contains(&input.index)) {
                    names.insert(out.index);
                }
            }
            Operation::AsTarget { out, input } | Operation::AsObjectSet { out, input } => {
                if names.contains(&input.index) {
                    names.insert(out.index);
                }
            }
            Operation::SelectMatching { out, objects, .. }
            | Operation::SelectEntering { out, objects, .. } => {
                if names.contains(&objects.index) {
                    names.insert(out.index);
                }
            }
            Operation::ApplyAction { kind, inputs, .. } => {
                return Some(
                    matches!(
                        kind,
                        ActionKind::DestroyObject
                            | ActionKind::DestroyObjects
                            | ActionKind::RelocateObject
                            | ActionKind::ManageLinkedExile
                            | ActionKind::ManageLinkedExileSet
                            | ActionKind::ManageMonarchExile
                            | ActionKind::ObjectSetZoneChange
                    ) && inputs
                        .first()
                        .is_some_and(|input| names.contains(&input.index)),
                );
            }
            Operation::ProposeEvent { kind, inputs }
            | Operation::ProposeEventWithResult { kind, inputs, .. } => {
                return Some(
                    matches!(kind, ProposalKind::ZoneMove | ProposalKind::DestroyObjects)
                        && inputs
                            .first()
                            .is_some_and(|input| names.contains(&input.index)),
                );
            }
            Operation::ForEach {
                collection,
                item,
                operations,
                ..
            } => {
                if names.contains(&collection.index) {
                    names.insert(item.index);
                }
                if let Some(moved) = first_change(operations, names) {
                    return Some(moved);
                }
            }
            Operation::Simultaneous { operations, .. } => {
                if let Some(moved) = first_change(operations, names) {
                    return Some(moved);
                }
            }
            Operation::If { .. }
            | Operation::ProposeZoneMoveThen { .. }
            | Operation::PayCost { .. }
            | Operation::ChooseOutsideCard { .. }
            | Operation::NativeCall { .. }
            | Operation::ReplaceDamage { .. }
            | Operation::ChangeSpell { .. }
            | Operation::EmitContribution { .. }
            | Operation::EmitSpellCostAdjustment { .. }
            | Operation::EmitPlayPermission { .. }
            | Operation::EmitProtection { .. }
            | Operation::EmitProhibition { .. }
            | Operation::EmitGraveyardExile { .. }
            | Operation::EmitDamageRule { .. }
            | Operation::EmitRestriction { .. } => return Some(false),
            Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ConstDuration { .. }
            | Operation::ConstScheduleBoundary { .. }
            | Operation::ConstVoteDomain { .. }
            | Operation::ConstEntryValueDomain { .. }
            | Operation::ConstCapturedRule { .. }
            | Operation::ConstCombatMembership { .. }
            | Operation::ConstSubtype { .. }
            | Operation::LoadCapture { .. }
            | Operation::ResolveRegion { .. }
            | Operation::Select { .. }
            | Operation::AggregateObjects { .. }
            | Operation::CountMoves { .. }
            | Operation::ValidateTarget { .. }
            | Operation::CalculateCost { .. }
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
            | Operation::Return
            | Operation::Fail { .. } => {}
        }
    }
    None
}
