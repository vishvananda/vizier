use std::collections::BTreeSet;

use crate::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, NativeRegistry, Operation, Program,
    ProgramKind, ProposalKind, Register, SelectorKind, ValueType, VerificationErrorKind, verify,
};

#[test]
fn selected_target_group_ordered_move_verifies_typed_operands_and_continuation() {
    let player = Register::new(0, ValueType::Player);
    let ability = Register::new(1, ValueType::Ability);
    let group = Register::new(2, ValueType::Int);
    let targets = Register::new(3, ValueType::TargetSet);
    let destination = Register::new(4, ValueType::Region);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, ability, destination],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MoveTargetsToRegionInChosenOrder),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: group,
                value: 2,
            },
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability, group],
                maximum: 8,
            },
            Operation::ApplyAction {
                kind: ActionKind::MoveTargetsToRegionInChosenOrder,
                inputs: vec![player, targets, destination],
                continuation_slot: Some(0),
                item_bound: 8,
            },
            Operation::Return,
        ],
    };

    let report = verify(&program, &NativeRegistry::default()).expect("ordered target-group move");
    assert_eq!(report.continuation_count, 1);
    if let Operation::ApplyAction { inputs, .. } = &mut program.operations[2] {
        inputs.swap(1, 2);
    }
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("target set and destination cannot be exchanged")
            .kind,
        VerificationErrorKind::RegisterTypeMismatch
    );
}

#[test]
fn top_objects_selector_verifies_bounded_region_and_count_operands() {
    let region = Register::new(0, ValueType::Region);
    let count = Register::new(1, ValueType::Int);
    let objects = Register::new(2, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![region, count],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::Select {
                out: objects,
                selector: SelectorKind::TopObjectsInRegion,
                inputs: vec![region, count],
                maximum: 4,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("bounded ordered-region selector");
    region_top_reorder_accepts_only_its_declared_optional_destination();
}

#[test]
fn simultaneous_zone_moves_verify_an_explicit_bounded_batch() {
    let target = Register::new(0, ValueType::Target);
    let destination = Register::new(1, ValueType::Region);
    let controller = Register::new(2, ValueType::Player);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, destination, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::ZoneMoveProposal]),
        operations: vec![
            Operation::Simultaneous {
                maximum: 1,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs: vec![target, destination, controller],
                }],
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("bounded simultaneous zone move");

    let Operation::Simultaneous { operations, .. } = &mut program.operations[0] else {
        unreachable!("simultaneous block")
    };
    let Operation::ProposeEvent { kind, .. } = &mut operations[0] else {
        unreachable!("zone-move proposal")
    };
    *kind = ProposalKind::LifeChange;
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("non-batch proposal cannot enter a simultaneous block")
            .kind,
        VerificationErrorKind::InvalidSimultaneousOperation
    );
}

#[test]
fn simultaneous_damage_accepts_resolution_kinds_and_aggregate_bounds() {
    let target = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::DamageProposal]),
        operations: vec![
            Operation::Simultaneous {
                maximum: 2048,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![target, amount],
                }],
            },
            Operation::Return,
        ],
    };
    for kind in [ProgramKind::Resolution, ProgramKind::TriggerResolution] {
        program.kind = kind;
        verify(&program, &NativeRegistry::default()).expect("typed damage batch");
    }
    let Operation::Simultaneous { maximum, .. } = &mut program.operations[0] else {
        unreachable!()
    };
    *maximum = 0;
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .unwrap_err()
            .kind,
        VerificationErrorKind::InvalidSimultaneousOperation
    );
}

#[test]
fn simultaneous_damage_rejects_mixed_branches_and_result_proposals() {
    let target = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    let condition = Register::new(2, ValueType::Bool);
    let destination = Register::new(3, ValueType::Region);
    let controller = Register::new(4, ValueType::Player);
    let damage = Operation::ProposeEvent {
        kind: ProposalKind::Damage,
        inputs: vec![target, amount],
    };
    for other in [
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![target, destination, controller],
        },
        Operation::ProposeEventWithResult {
            out: Register::new(5, ValueType::DamageResult),
            kind: ProposalKind::Damage,
            inputs: vec![target, amount],
        },
        Operation::Simultaneous {
            maximum: 1,
            operations: vec![damage.clone()],
        },
    ] {
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![target, amount, condition, destination, controller],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::DamageProposal,
                Capability::ZoneMoveProposal,
            ]),
            operations: vec![
                Operation::Simultaneous {
                    maximum: 2,
                    operations: vec![Operation::If {
                        condition,
                        then_operations: vec![damage.clone()],
                        else_operations: vec![other],
                    }],
                },
                Operation::Return,
            ],
        };
        assert_eq!(
            verify(&program, &NativeRegistry::default())
                .unwrap_err()
                .kind,
            VerificationErrorKind::InvalidSimultaneousOperation
        );
    }
}

/// `ReorderRegionTop` carries one optional destination for the object the
/// player takes out of the looked-at cards. The verifier accepts the contract
/// arity or the whole declared tail, and nothing between or beyond it.
fn region_top_reorder_accepts_only_its_declared_optional_destination() {
    let controller = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let hand = Register::new(2, ValueType::Region);
    let count = Register::new(3, ValueType::Int);
    let program = |inputs: Vec<Register>| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::ReorderRegionTop),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: library,
                kind: crate::RegionKind::Library,
                owner: Some(controller),
            },
            Operation::ResolveRegion {
                out: hand,
                kind: crate::RegionKind::Hand,
                owner: Some(controller),
            },
            Operation::ConstInt {
                out: count,
                value: 5,
            },
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                inputs,
                continuation_slot: Some(0),
                item_bound: 5,
            },
            Operation::Return,
        ],
    };

    assert_eq!(
        crate::ProgramAction::optional_inputs(ActionKind::ReorderRegionTop),
        &[ValueType::Region]
    );
    assert!(crate::ProgramAction::optional_inputs(ActionKind::MayShuffleLibrary).is_empty());
    verify(
        &program(vec![controller, library, count]),
        &NativeRegistry::default(),
    )
    .expect("plain top reorder");
    let report = verify(
        &program(vec![controller, library, count, hand]),
        &NativeRegistry::default(),
    )
    .expect("top reorder with a destination");
    assert_eq!(report.continuation_count, 1);
    assert_eq!(
        verify(
            &program(vec![controller, library, count, hand, library]),
            &NativeRegistry::default(),
        )
        .expect_err("the tail is taken whole")
        .kind,
        VerificationErrorKind::ArityMismatch
    );
    assert_eq!(
        verify(
            &program(vec![controller, library, count, count]),
            &NativeRegistry::default(),
        )
        .expect_err("the optional destination stays typed")
        .kind,
        VerificationErrorKind::RegisterTypeMismatch
    );
}

#[test]
fn library_shuffle_verifies_an_optional_exact_object_set() {
    let owner = Register::new(0, ValueType::Player);
    let excluded = Register::new(1, ValueType::ObjectSet);
    let program = |inputs| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![owner, excluded],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::ShuffleLibrary)]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                inputs,
                continuation_slot: None,
                item_bound: 8,
            },
            Operation::Return,
        ],
    };
    for inputs in [vec![owner], vec![owner, excluded]] {
        verify(&program(inputs), &NativeRegistry::default()).expect("typed library shuffle");
    }
    assert_eq!(
        verify(&program(vec![owner, owner]), &NativeRegistry::default())
            .unwrap_err()
            .kind,
        VerificationErrorKind::RegisterTypeMismatch
    );
    assert!(
        verify(
            &program(vec![owner, excluded, excluded]),
            &NativeRegistry::default()
        )
        .is_err()
    );
}

#[test]
fn library_reorder_verifies_exact_objects_and_edge() {
    let owner = Register::new(0, ValueType::Player);
    let objects = Register::new(1, ValueType::ObjectSet);
    let bottom = Register::new(2, ValueType::Bool);
    let program = |inputs| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![owner, objects, bottom],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ReorderLibraryObjects,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ReorderLibraryObjects,
                inputs,
                continuation_slot: None,
                item_bound: 3,
            },
            Operation::Return,
        ],
    };
    verify(
        &program(vec![owner, objects, bottom]),
        &NativeRegistry::default(),
    )
    .expect("bound library placement");
    assert_eq!(
        verify(
            &program(vec![owner, bottom, objects]),
            &NativeRegistry::default(),
        )
        .unwrap_err()
        .kind,
        VerificationErrorKind::RegisterTypeMismatch
    );
}
