use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, ScheduleBoundaryKind, ValueType,
    verify,
};

#[test]
fn schedule_program_verifies_an_explicit_boundary_contract() {
    let ability = Register::new(0, ValueType::Ability);
    let boundary = Register::new(1, ValueType::ScheduleBoundary);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ScheduleProgram,
        )]),
        operations: vec![
            Operation::ConstScheduleBoundary {
                out: boundary,
                value: ScheduleBoundaryKind::any(crate::ScheduleStep::End),
            },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                inputs: vec![ability, boundary],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    for tag in 1..=8 {
        let mut crossed = program.clone();
        let Operation::ConstScheduleBoundary { value, .. } = &mut crossed.operations[0] else {
            unreachable!();
        };
        *value = ScheduleBoundaryKind::from_tag(tag).unwrap();
        for kind in [
            ProgramKind::Resolution,
            ProgramKind::ActivatedCost,
            ProgramKind::TriggerResolution,
        ] {
            crossed.kind = kind;
            verify(&crossed, &NativeRegistry::default()).expect("typed schedule step and scope");
        }
    }
    let contract = ActionKind::ScheduleProgram.contract();
    assert_eq!(
        contract.inputs,
        &[ValueType::Ability, ValueType::ScheduleBoundary]
    );
    assert_eq!(
        contract.allowed_program_kinds,
        &[
            ProgramKind::Resolution,
            ProgramKind::ActivatedCost,
            ProgramKind::TriggerResolution
        ]
    );
    assert_eq!(contract.visibility, ActionVisibility::RulesAuthority);
    assert_eq!(contract.suspension, ActionSuspension::Never);

    let duration = Register::new(1, ValueType::Duration);
    let old_overloaded_program = Program {
        operations: vec![
            Operation::ConstDuration {
                out: duration,
                value: crate::DurationKind::UntilEndOfCombat,
            },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
        ..program
    };
    assert!(verify(&old_overloaded_program, &NativeRegistry::default()).is_err());
}

#[test]
fn cancellable_schedule_requires_player_and_positive_cost_operands() {
    let ability = Register::new(0, ValueType::Ability);
    let player = Register::new(1, ValueType::Player);
    let boundary = Register::new(2, ValueType::ScheduleBoundary);
    let cost = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![ability, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ScheduleCancellableProgram,
        )]),
        operations: vec![
            Operation::ConstScheduleBoundary {
                out: boundary,
                value: ScheduleBoundaryKind::controller(crate::ScheduleStep::Draw),
            },
            Operation::ConstInt {
                out: cost,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleCancellableProgram,
                inputs: vec![ability, boundary, player, cost],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    for tag in 1..=8 {
        let mut crossed = program.clone();
        let Operation::ConstScheduleBoundary { value, .. } = &mut crossed.operations[0] else {
            unreachable!();
        };
        *value = ScheduleBoundaryKind::from_tag(tag).unwrap();
        verify(&crossed, &NativeRegistry::default()).expect("typed cancellable schedule");
    }
    assert_eq!(
        ActionKind::ScheduleCancellableProgram.contract().inputs,
        &[
            ValueType::Ability,
            ValueType::ScheduleBoundary,
            ValueType::Player,
            ValueType::Int,
        ]
    );
}

#[test]
fn schedule_boundary_tags_preserve_step_and_player_scope() {
    use crate::ScheduleStep::{Draw, End, EndOfCombat, Upkeep};
    crate::duration::cleanup_tests::cleanup_boundary_tags_roundtrip_without_reusing_existing_tags();
    for (tag, boundary) in [
        (1, ScheduleBoundaryKind::any(EndOfCombat)),
        (2, ScheduleBoundaryKind::any(End)),
        (3, ScheduleBoundaryKind::controller(Draw)),
        (4, ScheduleBoundaryKind::any(Draw)),
        (5, ScheduleBoundaryKind::controller(EndOfCombat)),
        (6, ScheduleBoundaryKind::controller(End)),
        (7, ScheduleBoundaryKind::controller(Upkeep)),
        (8, ScheduleBoundaryKind::any(Upkeep)),
    ] {
        assert_eq!(boundary.tag(), tag);
        assert_eq!(ScheduleBoundaryKind::from_tag(tag), Some(boundary));
    }
    for tag in [0, 255] {
        assert_eq!(ScheduleBoundaryKind::from_tag(tag), None);
    }
}
