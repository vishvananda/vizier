//! Canonical typed conversion-success composition (CR 701.28).
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register,
    ValueType,
};

/// Convert the source and create a token only when conversion is permitted.
#[must_use]
pub fn then_token() -> Program {
    let source = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let token = Register::new(2, ValueType::Definition);
    let allowed = Register::new(3, ValueType::Bool);
    let count = Register::new(4, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, player, token],
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::TransformObject),
            Capability::CreateTokenProposal,
        ]
        .into(),
        operations: vec![
            Operation::Query {
                out: allowed,
                kind: QueryKind::SourceCanTransform,
                inputs: vec![source],
            },
            Operation::If {
                condition: allowed,
                then_operations: vec![
                    Operation::ApplyAction {
                        kind: ActionKind::TransformObject,
                        inputs: vec![source],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                    Operation::ConstInt {
                        out: count,
                        value: 1,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::CreateToken,
                        inputs: vec![token, player, count],
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

/// Offer to transform the exact entrant, provided ordinary transformation is possible.
#[must_use]
pub fn optional_entered_object() -> Program {
    let entered = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let target = Register::new(2, ValueType::Target);
    let possible = Register::new(3, ValueType::Bool);
    let options = Register::new(4, ValueType::DecisionOptionSet);
    let accepted = Register::new(5, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![entered, controller],
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::TransformObject),
        ]
        .into(),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: entered,
            },
            Operation::Query {
                out: possible,
                kind: QueryKind::SourceCanTransform,
                inputs: vec![target],
            },
            Operation::If {
                condition: possible,
                then_operations: vec![
                    Operation::Select {
                        out: options,
                        selector: vizier_rules::SelectorKind::BooleanOptions,
                        inputs: Vec::new(),
                        maximum: 2,
                    },
                    Operation::Choose {
                        out: accepted,
                        player: controller,
                        options,
                        kind: vizier_rules::DecisionKind::Boolean,
                        continuation_slot: 0,
                        maximum: 1,
                    },
                    Operation::If {
                        condition: accepted,
                        then_operations: vec![Operation::ApplyAction {
                            kind: ActionKind::TransformObject,
                            inputs: vec![target],
                            continuation_slot: None,
                            item_bound: 1,
                        }],
                        else_operations: Vec::new(),
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

/// The locked controller receives one card from a grouped public observation.
#[must_use]
pub fn token_damage_draw() -> Program {
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: vec![vizier_rules::CaptureSpec {
            tag: 0,
            kind: vizier_rules::CaptureKind::ControllerAtCreation,
            value_type: ValueType::Player,
        }],
        required_capabilities: [Capability::DrawProposal].into(),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: player,
            },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, count],
            },
            Operation::Return,
        ],
    }
}

/// Exile one legal card from the damaged player's graveyard.
#[must_use]
pub fn token_damage_exile() -> Program {
    let target = Register::new(0, ValueType::Target);
    let owner = Register::new(1, ValueType::Player);
    let exile = Register::new(2, ValueType::Region);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: [
            Capability::TargetValidation,
            Capability::OwnerQuery,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ]
        .into(),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: vec![target],
            },
            Operation::ResolveRegion {
                out: exile,
                kind: vizier_rules::RegionKind::Exile,
                owner: None,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![target, exile, owner],
            },
            Operation::Return,
        ],
    }
}

/// Copy an exiled target, offer its ordinary casting flow, and convert only after casting.
#[must_use]
pub fn token_damage_copy_cast() -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let source = Register::new(2, ValueType::Object);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, controller, source],
        captures: vec![vizier_rules::CaptureSpec {
            tag: 0,
            kind: vizier_rules::CaptureKind::ControllerAtCreation,
            value_type: ValueType::Player,
        }],
        required_capabilities: [
            Capability::ZoneMoveProposal,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CardCopyCast),
        ]
        .into(),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: controller,
            },
            Operation::ApplyAction {
                kind: ActionKind::CardCopyCast,
                inputs: vec![target, controller, source],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
