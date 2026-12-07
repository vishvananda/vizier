//! CR 701.63: the permanent's controller chooses counters or one N/N Spirit.
use std::collections::BTreeSet;
use vizier_content_text::counter_or_token::{self, Bindings};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, QueryKind,
    RegionKind, Register, ValueType,
};

#[must_use]
pub fn program(amount: u16, kind: ProgramKind) -> Option<Program> {
    if !matches!(
        kind,
        ProgramKind::TriggerResolution | ProgramKind::Resolution
    ) {
        return None;
    }
    let source = Register::new(0, ValueType::Object);
    let token = Register::new(1, ValueType::Definition);
    let controller = Register::new(2, ValueType::Player);
    let battlefield = Register::new(3, ValueType::Region);
    let available = Register::new(4, ValueType::Bool);
    let target = Register::new(5, ValueType::Target);
    let mut operations = Vec::new();
    let mut capabilities = BTreeSet::new();
    if amount != 0 {
        capabilities.extend([
            Capability::ControllerQuery,
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::PlayerDecision,
            Capability::CounterChangeProposal,
            Capability::CreateTokenProposal,
        ]);
        operations.extend([
            Operation::Query {
                out: controller,
                kind: QueryKind::Controller,
                inputs: vec![source],
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::Query {
                out: available,
                kind: QueryKind::ObjectInRegion,
                inputs: vec![source, battlefield],
            },
            Operation::AsTarget {
                out: target,
                input: source,
            },
        ]);
        operations.extend(counter_or_token::operations(
            Bindings {
                subject: target,
                controller,
                token,
                available,
            },
            6,
            crate::CounterKind::PlusOnePlusOne.runtime_tag(),
            amount,
        ));
    }
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![source, token],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    })
}

/// The token definition supplies N even when the zero program has no constants.
#[must_use]
pub fn matches(candidate: &Program, amount: u16) -> bool {
    program(amount, candidate.kind).as_ref() == Some(candidate)
}
