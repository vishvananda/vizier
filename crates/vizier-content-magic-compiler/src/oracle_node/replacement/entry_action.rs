//! "As this enters, ..." with operations that ask nothing: the entry runs them
//! first, as a resolution program of the entering object (rules 614.1c and
//! 614.12).

use oracle_ir_grammar::model::ir;

use crate::oracle_node::bindings::EventAmount;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::frame::replaced_event;
use crate::oracle_node::{NodeAbility, NodeBody, NodeReplacement};

/// Whether the engine can perform the operation without a question.
fn asks_nothing(operation: &ir::Operation) -> bool {
    matches!(
        operation,
        ir::Operation::Sacrifice { choose: None, .. }
            | ir::Operation::Mill { .. }
            | ir::Operation::KeywordEach {
                action: ir::ObjectKeywordAction::TurnFaceDown,
                ..
            }
    ) || super::super::hands::discards_controller_hand(operation)
}

pub(super) fn applies(body: &ir::Program) -> bool {
    !body.instructions.is_empty()
        && body.instructions.iter().all(|instruction| {
            matches!(instruction, ir::Instruction::Effect { operation, .. }
                if asks_nothing(operation))
        })
}

pub(super) fn lower(lowering: &mut Lowering, body: &ir::Program) -> Lowered<NodeAbility> {
    let outer = std::mem::replace(&mut lowering.entry_operation, true);
    let lowered = replaced_event::lower(lowering, body, EventAmount::Unavailable);
    lowering.entry_operation = outer;
    let lowered = lowered?;
    let plain = NodeBody {
        keyword_actions: lowered.keyword_actions.clone(),
        ..NodeBody::from_program(lowered.program.clone())
    };
    if lowered != plain {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no entry program of this shape"),
        ));
    }
    Ok(NodeAbility::Replacement(NodeReplacement {
        program: lowered.program,
        counter_keyword: None,
        entry_subtype: None,
        tokens: Vec::new(),
    }))
}
