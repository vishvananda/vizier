//! CR 607.2a. A program reads the record of the cards that its source
//! exiled when it selects them from that record.

use vizier_rules::{
    ObjectPredicate, Operation, PlayPermissionCards, Program, RestrictionKind, SelectorKind,
};

use crate::AbilityDefinition;

/// Whether a program reads the record. The engine writes the record only for
/// the cards of an object that has such a program.
#[must_use]
pub fn reads_exile_record(program: &Program) -> bool {
    let mut blocks = vec![program.operations.as_slice()];
    while let Some(block) = blocks.pop() {
        for operation in block {
            if let Operation::Select { selector, .. } = operation
                && *selector == SelectorKind::ObjectsExiledWithObject
            {
                return true;
            }
            if let Operation::EmitRestriction { kind, .. } = operation
                && *kind == RestrictionKind::LookAtExiledWithSource
            {
                return true;
            }
            if let Operation::SelectMatching { predicate, .. }
            | Operation::SelectEntering { predicate, .. }
            | Operation::EmitProtection {
                quality: predicate, ..
            }
            | Operation::CountMoves {
                predicate: Some(predicate),
                ..
            }
            | Operation::EmitProhibition {
                predicate: Some(predicate),
                ..
            }
            | Operation::EmitSpellCostAdjustment {
                predicate: Some(predicate),
                ..
            }
            | Operation::EmitPlayPermission {
                predicate: Some(predicate),
                ..
            }
            | Operation::EmitGraveyardExile {
                predicate: Some(predicate),
                ..
            } = operation
                && compares_exiled(predicate)
            {
                return true;
            }
            if let Operation::EmitPlayPermission { permission, .. } = operation
                && matches!(permission.cards, PlayPermissionCards::ExiledWith(_))
            {
                return true;
            }
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                blocks.push(then_operations);
                blocks.push(else_operations);
            }
            if let Operation::ForEach { operations, .. }
            | Operation::Simultaneous { operations, .. } = operation
            {
                blocks.push(operations);
            }
        }
    }
    false
}

fn compares_exiled(predicate: &ObjectPredicate) -> bool {
    matches!(predicate, ObjectPredicate::SharesWithExiled { .. })
        || predicate.children().iter().any(compares_exiled)
}

/// Whether a target or the trigger of the ability compares an object with the
/// cards of the record, which no program operation shows.
#[must_use]
pub fn targets_read_exile_record(ability: &AbilityDefinition) -> bool {
    crate::release_flags::a_target_or_trigger_tests(ability, compares_exiled)
        || crate::release_flags::a_target_domain(
            ability,
            crate::TargetObjectDomain::ExiledWithSource,
        )
}
