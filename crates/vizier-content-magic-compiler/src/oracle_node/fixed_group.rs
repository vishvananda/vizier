//! "1 damage to any target, 2 damage to another target": a group of a printed
//! number of targets, whose body reads each member by its place (rule
//! 601.2c). The first such read declares one parameter for each member. The
//! engine fills them in order, and the check as the ability resolves leaves
//! out a member that became illegal (rule 608.2b).
//!
//! Work: one parameter and one check for each member of the group.

use vizier_rules::{Capability, Operation, Register, ValueType};

use super::bindings::Scope;

/// The member of a fixed group, or none when the slot holds no such group.
pub(super) fn member(scope: &mut Scope, slot: u16, index: u16) -> Option<Register> {
    let (position, count) = scope.bindings.fixed_group(slot)?;
    if index >= count {
        return None;
    }
    scope.emitter.require(Capability::TargetValidation);
    let mut read = None;
    for place in 0..count {
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(slot, place, target, false);
        scope.emitter.push_prelude(Operation::ValidateTarget {
            target,
            target_spec: position,
        });
        if place == index {
            read = Some(target);
        }
    }
    read
}
