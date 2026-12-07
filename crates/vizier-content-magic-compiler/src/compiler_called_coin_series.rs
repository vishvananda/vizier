//! Link the series producer to the typed win-count consumer.

use crate::{AbilityKind, AbilitySpec, CounterKind};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    ProposalKind, Register, ValueType,
};

pub(super) fn primary(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Triggered || !spec.targets.is_empty() || spec.mode_choice.is_some()
    {
        return None;
    }
    let ability = Register::new(0, ValueType::Ability);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: [Capability::CoreAction(ActionKind::StartCalledCoinSeries)].into(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::StartCalledCoinSeries,
                inputs: vec![ability],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn counters(counter: CounterKind) -> Program {
    let wins = Register::new(0, ValueType::Int);
    let source = Register::new(1, ValueType::Target);
    let kind = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![wins, source],
        captures: Vec::new(),
        required_capabilities: [Capability::CounterChangeProposal].into(),
        operations: vec![
            Operation::ConstInt {
                out: kind,
                value: counter.runtime_tag(),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source, kind, wins],
            },
            Operation::Return,
        ],
    }
}
