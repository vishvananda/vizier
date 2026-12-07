//! An Aura's exact graveyard successor is returned by its departed host's controller.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

#[must_use]
pub fn program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let host = Register::new(1, ValueType::Object);
    let owner = Register::new(2, ValueType::Player);
    let controller = Register::new(3, ValueType::Player);
    let graveyard = Register::new(4, ValueType::Region);
    let successor = Register::new(5, ValueType::Object);
    let battlefield = Register::new(6, ValueType::Region);
    let creature_type = Register::new(7, ValueType::Int);
    let candidates = Register::new(8, ValueType::ObjectSet);
    let optional = Register::new(9, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, host],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::OwnerQuery,
            Capability::ControllerQuery,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::GraveyardAttachmentChoice),
        ]),
        operations: vec![
            Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![source],
            },
            Operation::Query {
                out: controller,
                kind: QueryKind::Controller,
                inputs: vec![host],
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(owner),
            },
            Operation::Query {
                out: successor,
                kind: QueryKind::ImmediateSuccessorInRegion,
                inputs: vec![source, graveyard],
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: creature_type,
                value: i64::from(crate::PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: candidates,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, creature_type],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstBool {
                out: optional,
                value: false,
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
pub fn source_parameter(value: &Program) -> Option<Register> {
    static CANONICAL: std::sync::OnceLock<Program> = std::sync::OnceLock::new();
    (value == CANONICAL.get_or_init(program)).then(|| value.parameters[0])
}
