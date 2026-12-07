//! Canonical resolution programs for player-attached Aura triggers.
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DecisionKind, IR_VERSION,
    Operation, Program, ProgramKind, ProposalKind, Register, SelectorKind, ValueType,
};

/// Bind a player parameter to the controller retained when the trigger was created.
pub fn bind_controller(program: &mut Program, controller: Register) {
    debug_assert_eq!(controller.value_type, ValueType::Player);
    let tag = program
        .captures
        .iter()
        .map(|c| c.tag)
        .max()
        .map_or(0, |tag| tag + 1);
    program.captures.push(CaptureSpec {
        tag,
        kind: CaptureKind::ControllerAtCreation,
        value_type: ValueType::Player,
    });
    program.operations.insert(
        0,
        Operation::Capture {
            capture_tag: tag,
            value: controller,
        },
    );
}

#[must_use]
pub fn each_draws_program() -> Program {
    let controller = Register::new(0, ValueType::Player);
    let active = Register::new(1, ValueType::Player);
    let count = Register::new(2, ValueType::Int);
    let mut program = program(
        vec![controller, active],
        BTreeSet::from([Capability::DrawProposal]),
        vec![
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![active, count],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![controller, count],
            },
            Operation::Return,
        ],
    );
    bind_controller(&mut program, controller);
    program
}

#[must_use]
pub fn attached_player_life_draw_gain_program() -> Program {
    let controller = Register::new(0, ValueType::Player);
    let attached_player = Register::new(1, ValueType::Player);
    let loss = Register::new(2, ValueType::Int);
    let draw = Register::new(3, ValueType::Int);
    let gain = Register::new(4, ValueType::Int);
    let mut program = program(
        vec![controller, attached_player],
        BTreeSet::from([Capability::DrawProposal, Capability::LifeChangeProposal]),
        vec![
            Operation::ConstInt {
                out: loss,
                value: -2,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![attached_player, loss],
            },
            Operation::ConstInt {
                out: draw,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![controller, draw],
            },
            Operation::ConstInt {
                out: gain,
                value: 2,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, gain],
            },
            Operation::Return,
        ],
    );
    bind_controller(&mut program, controller);
    program
}

#[must_use]
pub fn optional_attach_to_attacking_player_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let options = Register::new(2, ValueType::DecisionOptionSet);
    let chosen = Register::new(3, ValueType::Bool);
    let mut program = program(
        vec![target, controller],
        BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(vizier_rules::ActionKind::AttachSourceToTarget),
            Capability::TargetValidation,
        ]),
        vec![
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: Vec::new(),
                maximum: 2,
            },
            Operation::Choose {
                out: chosen,
                player: controller,
                options,
                kind: DecisionKind::Boolean,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::If {
                condition: chosen,
                then_operations: vec![Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::AttachSourceToTarget,
                    inputs: vec![target],
                    continuation_slot: None,
                    item_bound: 1,
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    );
    bind_controller(&mut program, controller);
    program
}

fn program(
    parameters: Vec<Register>,
    required_capabilities: BTreeSet<Capability>,
    operations: Vec<Operation>,
) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    }
}
