use super::*;
use vizier_rules::{Capability, Program, Register};

fn program() -> Program {
    let player = Register::new(0, ValueType::Player);
    let kind = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    let validation = Register::new(3, ValueType::Int);
    let source = Register::new(4, ValueType::Target);
    let duration = Register::new(5, ValueType::Duration);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, kind, source],
        captures: Vec::new(),
        required_capabilities: [
            ActionKind::AddValidatedResource,
            ActionKind::RestrictObjectUntap,
        ]
        .into_iter()
        .map(Capability::CoreAction)
        .collect(),
        operations: vec![
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ConstInt {
                out: validation,
                value: vizier_rules::RESOURCE_VALIDATION_NONE,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddValidatedResource,
                inputs: vec![player, kind, amount, validation],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilNextStep {
                    player: DurationPlayer::EffectController,
                    step: DurationStep::Upkeep,
                },
            },
            Operation::ApplyAction {
                kind: ActionKind::RestrictObjectUntap,
                inputs: vec![source, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn admission_and_rendering_reject_changed_subject_duration_or_extra_effects() {
    let original = program();
    assert!(valid(&original));
    let mut wrong_subject = original.clone();
    let Operation::ApplyAction { inputs, .. } = &mut wrong_subject.operations[4] else {
        unreachable!()
    };
    inputs[0] = original.parameters[0];
    assert!(!valid(&wrong_subject));
    let mut wrong_duration = original.clone();
    let Operation::ConstDuration { value, .. } = &mut wrong_duration.operations[3] else {
        unreachable!()
    };
    *value = DurationKind::UntilEndOfTurn;
    assert!(!valid(&wrong_duration));
    let mut missing_rider = original.clone();
    missing_rider.operations.remove(4);
    assert!(!valid(&missing_rider));
    let mut extra_effect = original.clone();
    extra_effect
        .operations
        .insert(5, original.operations[2].clone());
    assert!(!valid(&extra_effect));
    let mut wrong_amount = original;
    let Operation::ConstInt { value, .. } = &mut wrong_amount.operations[0] else {
        unreachable!()
    };
    *value = 2;
    assert!(!valid(&wrong_amount));
}
