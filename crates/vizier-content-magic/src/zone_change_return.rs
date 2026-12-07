//! Return only the graveyard incarnation of an observed zone change.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, DurationKind, Operation, Program, ProgramKind, ProposalKind, QueryKind,
    RegionKind, Register, ValueType,
};

#[derive(Clone, Copy)]
pub enum Destination {
    OwnerHand,
    ControllerBattlefield,
}

#[must_use]
pub fn program(destination: Destination) -> Program {
    let object = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let owner = Register::new(2, ValueType::Player);
    let graveyard = Register::new(3, ValueType::Region);
    let eligible = Register::new(4, ValueType::Bool);
    let target = Register::new(5, ValueType::Target);
    let region = Register::new(6, ValueType::Region);
    let (kind, region_owner) = match destination {
        Destination::OwnerHand => (RegionKind::Hand, Some(owner)),
        Destination::ControllerBattlefield => (RegionKind::Battlefield, None),
    };
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::OwnerQuery,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![object],
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(owner),
            },
            Operation::Query {
                out: eligible,
                kind: QueryKind::ObjectInRegion,
                inputs: vec![object, graveyard],
            },
            Operation::If {
                condition: eligible,
                then_operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: object,
                    },
                    Operation::ResolveRegion {
                        out: region,
                        kind,
                        owner: region_owner,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs: vec![target, region, controller],
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

/// The delayed trigger carries the battlefield predecessor. Only the immediate
/// successor in its owner's graveyard can return and arm the control-loss trigger.
#[must_use]
pub fn scheduled_battlefield_with_control_loss() -> Program {
    let predecessor = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let owner = Register::new(3, ValueType::Player);
    let graveyard = Register::new(4, ValueType::Region);
    let successor = Register::new(5, ValueType::Object);
    let target = Register::new(6, ValueType::Target);
    let battlefield = Register::new(7, ValueType::Region);
    let duration = Register::new(8, ValueType::Duration);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![predecessor, controller, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::OwnerQuery,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::CreateDelayedTriggeredAbility),
        ]),
        operations: vec![
            Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![predecessor],
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(owner),
            },
            Operation::Query {
                out: successor,
                kind: QueryKind::ImmediateSuccessorInRegion,
                inputs: vec![predecessor, graveyard],
            },
            Operation::AsTarget {
                out: target,
                input: successor,
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![target, battlefield, controller],
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::Permanent,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDelayedTriggeredAbility,
                inputs: vec![ability, target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
