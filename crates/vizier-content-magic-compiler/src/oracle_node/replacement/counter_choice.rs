//! "This creature enters with your choice of a flying counter or a first
//! strike counter on it" (rules 122.1b and 614.1c).
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use vizier_content_magic::entry_counter_choice::{EntryCounterChoice, NO_KIND};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use super::{Lowered, Lowering, NodeCapability, NodeReplacement};
use crate::oracle_node::vocabulary;

/// The as-enters declaration of the offered kinds. The amount is one counter,
/// or two different kinds of three.
pub(super) fn lower(
    lowering: &mut Lowering,
    change: &ir::EventChange,
    offered: &ir::BattlefieldState,
) -> Lowered<NodeReplacement> {
    let Some(choice) = declaration(offered) else {
        return Err(lowering.refuse(
            "EventChange",
            change,
            NodeCapability::Engine("no entry choice of these counters"),
        ));
    };
    Ok(NodeReplacement {
        program: program(choice),
        counter_keyword: None,
        entry_subtype: None,
        tokens: Vec::new(),
    })
}

fn declaration(offered: &ir::BattlefieldState) -> Option<EntryCounterChoice> {
    let ir::BattlefieldState::CountersOfChoice {
        kinds,
        amount,
        distinct,
    } = offered
    else {
        return None;
    };
    let count = if matches!(amount, ir::Expr::Constant(1)) {
        1
    } else if matches!(amount, ir::Expr::Constant(2)) && *distinct {
        2
    } else {
        return None;
    };
    let (kinds, third) = match kinds.as_slice() {
        [first, second] => ([first, second], None),
        [first, second, third] => ([first, second], Some(third)),
        _ => return None,
    };
    let [first, second] = kinds;
    let choice = EntryCounterChoice {
        count,
        kinds: [
            vocabulary::resolved_counter(first)?,
            vocabulary::resolved_counter(second)?,
        ],
        third: match third {
            Some(kind) => Some(vocabulary::resolved_counter(kind)?),
            None => None,
        },
    };
    choice.is_valid().then_some(choice)
}

fn program(choice: EntryCounterChoice) -> Program {
    let [first, second] = choice.kinds;
    let values = [
        i64::from(choice.count),
        first.runtime_tag(),
        second.runtime_tag(),
        choice
            .third
            .map_or(NO_KIND, vizier_rules::CounterKind::runtime_tag),
    ];
    let registers = [0, 1, 2, 3].map(|index| Register::new(index, ValueType::Int));
    let mut operations = registers
        .into_iter()
        .zip(values)
        .map(|(out, value)| Operation::ConstInt { out, value })
        .collect::<Vec<_>>();
    operations.push(Operation::ApplyAction {
        kind: ActionKind::ChooseEntryCounters,
        inputs: registers.to_vec(),
        continuation_slot: Some(0),
        item_bound: 1,
    });
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseEntryCounters),
        ]),
        operations,
    }
}
