//! The created triggers of the modes of one ability. The ability has two
//! payloads at most: modes that create the same trigger share the first, and
//! a mode that creates another one arms the second.

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Operation, Program, Register, ValueType};

use super::NodeBody;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::group::{self, NodePart};
use crate::oracle_node::{emit, staged_actions};

/// Whether the program of a mode does nothing that a watcher could miss.
pub(in crate::oracle_node) fn creates_only(program: &Program) -> bool {
    program
        .operations
        .iter()
        .all(|operation| matches!(operation, Operation::Return) || emit::silent(operation))
}

/// Take the watchers of the modes and return the one that the whole ability
/// holds. With one chosen mode no other mode runs beside its creation. With
/// several, a mode that creates a second payload does nothing but create, so
/// no watcher misses an event of another mode (rule 603.7a).
pub(super) fn merge(
    lowering: &mut Lowering,
    selection: &ir::ModeSelection,
    (maximum, allow_repetition): (u16, bool),
    modes: &mut [NodeBody],
) -> Lowered<Option<Box<NodePart>>> {
    let mut held: Option<Box<NodePart>> = None;
    let creation_only = modes.iter().all(|mode| creates_only(&mode.program));
    for mode in modes {
        let Some(part) = mode.scheduled.take_if(|part| part.is_created_watch()) else {
            continue;
        };
        let second = group::share(&mut held, *part).map_err(|()| {
            lowering.refuse(
                "ModeSelection",
                selection,
                NodeCapability::Engine("modes that create more than two triggers"),
            )
        })?;
        if second {
            arm_second(&mut mode.program);
        }
    }
    let several = maximum > 1 || allow_repetition;
    if held.is_some() && several && (allow_repetition || !creation_only) {
        return Err(lowering.refuse(
            "ModeSelection",
            selection,
            NodeCapability::Engine("created trigger of one of several chosen modes"),
        ));
    }
    Ok(held)
}

/// Give each creating action of a mode's program the index of the second
/// payload, which its own lowering could not know.
fn arm_second(program: &mut Program) {
    let index = Register {
        index: staged_actions::next_register(program),
        value_type: ValueType::Int,
    };
    add_index(&mut program.operations, index);
    program.operations.insert(
        0,
        Operation::ConstInt {
            out: index,
            value: 1,
        },
    );
}

fn add_index(operations: &mut [Operation], index: Register) {
    for operation in operations {
        if let Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs,
            ..
        } = operation
        {
            inputs.push(index);
        } else if let Operation::ForEach { operations, .. } = operation {
            add_index(operations, index);
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            add_index(then_operations, index);
            add_index(else_operations, index);
        }
    }
}
