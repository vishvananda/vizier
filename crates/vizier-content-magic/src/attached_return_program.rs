//! Canonical typed program for attached-object returns to their owners' hands.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind,
    Register, ValueType,
};

/// Return the attached object, optionally together with the exact source incarnation.
#[must_use]
pub fn attached_owner_hand_return_program(returns_source: bool) -> Program {
    let source = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let attached_hand = Register::new(2, ValueType::Region);
    let tapped = Register::new(3, ValueType::Bool);
    let mut required_capabilities = BTreeSet::from([
        Capability::CoreAction(ActionKind::MoveAttachedObject),
        Capability::RegionQuery,
    ]);
    let mut operations = vec![
        // The action resolves the attached object's owner from the live
        // attachment. This region supplies the hand zone to the action.
        Operation::ResolveRegion {
            out: attached_hand,
            kind: RegionKind::Hand,
            owner: Some(controller),
        },
        Operation::ConstBool {
            out: tapped,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::MoveAttachedObject,
            inputs: vec![source, attached_hand, controller, tapped],
            continuation_slot: None,
            item_bound: 1,
        },
    ];

    if returns_source {
        let source_owner = Register::new(4, ValueType::Player);
        let source_hand = Register::new(5, ValueType::Region);
        required_capabilities.extend([Capability::OwnerQuery, Capability::ZoneMoveProposal]);
        operations.extend([
            Operation::Query {
                out: source_owner,
                kind: QueryKind::Owner,
                inputs: vec![source],
            },
            Operation::ResolveRegion {
                out: source_hand,
                kind: RegionKind::Hand,
                owner: Some(source_owner),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![source, source_hand, controller],
            },
        ]);
    }
    operations.push(Operation::Return);

    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities,
        operations,
    }
}
