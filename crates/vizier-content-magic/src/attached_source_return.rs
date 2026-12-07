//! The exact incarnation bound by an attached-object departure trigger.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, RegionKind, Register, ValueType,
};

#[must_use]
pub fn program(optional: bool) -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let target = Register::new(2, ValueType::Target);
    let owner = Register::new(3, ValueType::Player);
    let hand = Register::new(4, ValueType::Region);
    let graveyard = Register::new(5, ValueType::Region);
    let eligible = Register::new(6, ValueType::Bool);
    let mut operations = vec![Operation::Query {
        out: owner,
        kind: QueryKind::ObjectOwner,
        inputs: vec![source],
    }];
    let mut movement = vec![
        Operation::AsTarget {
            out: target,
            input: source,
        },
        Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(owner),
        },
    ];
    let mut capabilities = BTreeSet::from([Capability::OwnerQuery, Capability::RegionQuery]);
    if optional {
        capabilities.extend([
            Capability::StateQuery,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayMoveObject),
        ]);
        movement.push(Operation::ApplyAction {
            kind: ActionKind::MayMoveObject,
            inputs: vec![controller, target, hand, owner],
            continuation_slot: Some(0),
            item_bound: 1,
        });
        operations.extend([
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(controller),
            },
            Operation::Query {
                out: eligible,
                kind: QueryKind::ObjectInRegion,
                inputs: vec![source, graveyard],
            },
            Operation::If {
                condition: eligible,
                then_operations: movement,
                else_operations: Vec::new(),
            },
        ]);
    } else {
        capabilities.insert(Capability::ZoneMoveProposal);
        movement.push(Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![target, hand, owner],
        });
        operations.extend(movement);
    }
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    }
}

/// A mandatory source return followed independently by one token creation.
#[must_use]
pub fn token_program() -> Program {
    let mut program = program(false);
    let token = Register::new(7, ValueType::Definition);
    let one = Register::new(8, ValueType::Int);
    let controller = program.parameters[1];
    program.parameters.push(token);
    program
        .required_capabilities
        .insert(Capability::CreateTokenProposal);
    program.operations.pop();
    program.operations.extend([
        Operation::ConstInt { out: one, value: 1 },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs: vec![token, controller, one],
        },
        Operation::Return,
    ]);
    program
}

#[must_use]
pub fn is_token_program(value: &Program) -> bool {
    static TOKEN: std::sync::OnceLock<Program> = std::sync::OnceLock::new();
    value == TOKEN.get_or_init(token_program)
}

#[must_use]
pub fn is_program(value: &Program, optional: bool) -> bool {
    static OPTIONAL: std::sync::OnceLock<Program> = std::sync::OnceLock::new();
    static REQUIRED: std::sync::OnceLock<Program> = std::sync::OnceLock::new();
    let canonical = if optional { &OPTIONAL } else { &REQUIRED };
    value == canonical.get_or_init(|| program(optional))
}

#[must_use]
pub fn valid_capture(
    ability: &crate::AbilityDefinition,
    catalog: &crate::DefinitionCatalog,
) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.captures == [crate::TriggerCapture::SourceZoneChangeSuccessor]
            && matches!(
                trigger.subject,
                crate::TriggerSubject::AttachedObject
                    | crate::TriggerSubject::AttachedObjectMatching
            )
            && trigger.event == crate::TriggerEventKind::ZoneChange
            && trigger.from_zone == Some(crate::AbilityZone::Battlefield)
            && trigger.to_zone == Some(crate::AbilityZone::Graveyard)
            && ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id))
                .is_some_and(|value| {
                    is_program(value, true) || is_program(value, false) || is_token_program(value)
                })
    })
}
