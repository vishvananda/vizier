//! Optional return of a departed Aura followed by attaching it to a creature
//! that shares a type with its former host.

use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS,
    ObjectRelationKind, Operation, Program, ProgramKind, QueryKind, RegionKind, Register,
    SelectorKind, ValueType,
};

#[must_use]
pub fn program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let departed_host = Register::new(1, ValueType::Object);
    let controller = Register::new(2, ValueType::Player);
    let graveyard = Register::new(3, ValueType::Region);
    let successor = Register::new(4, ValueType::Object);
    let relation = Register::new(5, ValueType::Int);
    let candidates = Register::new(6, ValueType::ObjectSet);

    let optional = Register::new(7, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, departed_host, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::GraveyardAttachmentChoice),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(controller),
            },
            Operation::Query {
                out: successor,
                kind: QueryKind::ImmediateSuccessorInRegion,
                inputs: vec![source, graveyard],
            },
            Operation::ConstInt {
                out: relation,
                value: ObjectRelationKind::SharesCreatureType.runtime_tag(),
            },
            Operation::Select {
                out: candidates,
                selector: SelectorKind::RelatedObjectsOfObject,
                inputs: vec![departed_host, relation],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstBool {
                out: optional,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::GraveyardAttachmentChoice,
                inputs: vec![controller, successor, candidates, optional],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn parameters(program: &Program) -> Option<(Register, Register)> {
    is_program(program).then(|| (program.parameters[0], program.parameters[1]))
}

#[must_use]
pub fn is_program(value: &Program) -> bool {
    static PROGRAM: std::sync::OnceLock<Program> = std::sync::OnceLock::new();
    value == PROGRAM.get_or_init(program)
}
