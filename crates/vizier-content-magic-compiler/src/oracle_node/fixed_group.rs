//! "1 damage to any target, 2 damage to another target": a group of a printed
//! number of targets, whose body reads each member by its place (rule
//! 601.2c). The first such read declares one parameter for each member. The
//! engine fills them in order, and the check as the ability resolves leaves
//! out a member that became illegal (rule 608.2b).
//!
//! Work: one parameter and one check for each member of the group.

use vizier_rules::{Capability, Operation, QueryKind, Register, ValueType};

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

/// The objects of the two targets of a slot of two, each read before the
/// target is validated: a target that became illegal is still read, as it is
/// or as it last was (rules 608.2b and 608.2h). `None` for another slot.
pub(super) fn both_objects(scope: &mut Scope, slot: u16) -> Option<(Register, Register)> {
    let (position, count) = scope.bindings.fixed_group(slot)?;
    if count != 2 || scope.bindings.target(slot, 0).is_some() {
        return None;
    }
    scope.emitter.require(Capability::TargetValidation);
    scope.emitter.require(Capability::StateQuery);
    let mut read = |place| {
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(slot, place, target, false);
        let object = scope.emitter.register(ValueType::Object);
        scope.emitter.push_prelude(Operation::Query {
            out: object,
            kind: QueryKind::TargetObject,
            inputs: vec![target],
        });
        scope.emitter.push_prelude(Operation::ValidateTarget {
            target,
            target_spec: position,
        });
        object
    };
    Some((read(0), read(1)))
}
