//! Nonempty color-set choices expressed with ordinary scalar continuations.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, ContributionKind, DecisionKind, DurationKind,
    Operation, Program, ProgramKind, Register, SelectorKind, ValueType,
};

fn captures() -> Vec<CaptureSpec> {
    let mut captures = vec![CaptureSpec {
        tag: 0,
        kind: CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    }];
    captures.extend((1..=5).map(|tag| CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Color,
    }));
    captures
}

fn program(kind: ProgramKind, operations: Vec<Operation>) -> Program {
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: Vec::new(),
        captures: captures(),
        required_capabilities: BTreeSet::new(),
        operations,
    }
}

/// Choose at least one color; after each choice the controller may finish.
/// Repeated colors pad unused capture slots without changing their set union.
#[must_use]
pub fn resolution() -> Program {
    color_set_resolution(ProgramKind::Resolution, DurationKind::Permanent)
}

#[must_use]
pub fn trigger_resolution() -> Program {
    color_set_resolution(ProgramKind::TriggerResolution, DurationKind::Permanent)
}

/// Replace the targeted object's colors only until cleanup.
#[must_use]
pub fn until_end_of_turn() -> Program {
    color_set_resolution(ProgramKind::Resolution, DurationKind::UntilEndOfTurn)
}

fn color_set_resolution(kind: ProgramKind, lifetime: DurationKind) -> Program {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let options = Register::new(3, ValueType::DecisionOptionSet);
    let more_options = Register::new(4, ValueType::DecisionOptionSet);
    let duration = Register::new(15, ValueType::Duration);
    let mut operations = vec![
        Operation::Select {
            out: options,
            selector: SelectorKind::ColorOptions,
            inputs: vec![],
            maximum: 5,
        },
        Operation::Select {
            out: more_options,
            selector: SelectorKind::BooleanOptions,
            inputs: vec![],
            maximum: 2,
        },
        Operation::Capture {
            capture_tag: 0,
            value: target,
        },
    ];
    operations.extend(choose(0));
    operations.extend([
        Operation::ConstDuration {
            out: duration,
            value: lifetime,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    let mut program = program(kind, operations);
    program.parameters = vec![target, player, ability];
    program.required_capabilities = BTreeSet::from([
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::CreateContinuousEffect),
    ]);
    program
}

fn choose(index: u16) -> Vec<Operation> {
    let color = Register::new(5 + index * 2, ValueType::Color);
    let more = Register::new(6 + index * 2, ValueType::Bool);
    let mut operations = vec![
        Operation::Choose {
            out: color,
            player: Register::new(1, ValueType::Player),
            options: Register::new(3, ValueType::DecisionOptionSet),
            kind: DecisionKind::Color,
            continuation_slot: index * 2,
            maximum: 1,
        },
        Operation::Capture {
            capture_tag: index + 1,
            value: color,
        },
    ];
    if index < 4 {
        operations.extend([
            Operation::Choose {
                out: more,
                player: Register::new(1, ValueType::Player),
                options: Register::new(4, ValueType::DecisionOptionSet),
                kind: DecisionKind::Boolean,
                continuation_slot: index * 2 + 1,
                maximum: 1,
            },
            Operation::If {
                condition: more,
                then_operations: choose(index + 1),
                else_operations: (index + 2..=5)
                    .map(|capture_tag| Operation::Capture {
                        capture_tag,
                        value: color,
                    })
                    .collect(),
            },
        ]);
    }
    operations
}

/// The same nonempty choice applied to the resolving trigger's source.
#[must_use]
pub fn source_trigger_resolution() -> Program {
    Program {
        kind: ProgramKind::TriggerResolution,
        ..resolution()
    }
}

/// One color-layer contribution replaces all previous colors with the union.
#[must_use]
pub fn contribution() -> Program {
    program(
        ProgramKind::ContinuousContribution,
        vec![
            Operation::EmitContribution {
                kind: ContributionKind::SetSourceChosenColor,
                inputs: vec![],
            },
            Operation::Return,
        ],
    )
}
