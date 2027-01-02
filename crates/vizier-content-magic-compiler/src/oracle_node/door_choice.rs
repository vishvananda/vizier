//! "Lock or unlock a door of target Room you control" (rule 709.5). A door is
//! either locked or unlocked, so each door offers one of the two actions and
//! the player chooses only the door.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, DecisionKind, Operation, SelectorKind, ValueType};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering};
use super::keyword_action::{controller_acts, permanent_operand};
use super::operation::apply;

/// Ask which door, the left one first, and change its lock.
pub(super) fn lock_or_unlock(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    if scope.resolution != Resolution::Activated {
        return Err(lowering.refuse(
            "Operation",
            operation,
            super::context::NodeCapability::Engine("a door choice outside an activated ability"),
        ));
    }
    let room = permanent_operand(lowering, scope, object, "room")?;
    let player = scope.controller();
    let doors = scope.emitter.constant(2);
    let chosen = super::listed_choice::ask_from(
        scope,
        SelectorKind::BranchOptions,
        vec![doors],
        DecisionKind::Branch,
        ValueType::Int,
        2,
    );
    super::listed_choice::read(scope, chosen);
    let first = scope
        .emitter
        .constant(i64::from(1 + crate::ROOM_TOGGLE_OFFSET));
    let door = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedAdd {
        out: door,
        left: chosen,
        right: first,
    });
    let change = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: change,
        value: true,
    });
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::RoomDoorChange));
    apply(
        scope,
        ActionKind::RoomDoorChange,
        vec![room, door, change, player],
        1,
    );
    Ok(())
}
