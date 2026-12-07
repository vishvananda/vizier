#[allow(
    clippy::wildcard_imports,
    reason = "this private test shard shares its parent module's imports"
)]
use super::*;

#[test]
fn draw_then_chosen_discard_verifies_its_private_continuation_contract() {
    let player = Register::new(0, ValueType::Player);
    let draw = Register::new(1, ValueType::Int);
    let discard = Register::new(2, ValueType::Int);
    let only_drawn = Register::new(3, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::DrawProposal,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::DrawThenDiscardChosen),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: draw,
                value: 2,
            },
            Operation::ConstInt {
                out: discard,
                value: 3,
            },
            Operation::ConstBool {
                out: only_drawn,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::DrawThenDiscardChosen,
                inputs: vec![player, draw, discard, only_drawn],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };

    let report = verify(&program, &NativeRegistry::default()).expect("draw-then-discard action");
    assert_eq!(report.continuation_count, 1);
    assert_eq!(
        ActionKind::DrawThenDiscardChosen.contract().visibility,
        ActionVisibility::ControllerPrivate
    );
    assert_eq!(
        ActionKind::DrawThenDiscardChosen.contract().suspension,
        ActionSuspension::TypedContinuation
    );
}

#[test]
fn draw_observation_and_linked_exile_actions_verify_typed_contracts() {
    let player = Register::new(0, ValueType::Player);
    let allowed_types = Register::new(1, ValueType::Int);
    let target = Register::new(2, ValueType::Target);
    let include_attached_auras = Register::new(3, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::DrawProposal,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::DrawRevealDiscardUnlessCardTypes),
            Capability::CoreAction(
                ActionKind::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps,
            ),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: allowed_types,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::DrawRevealDiscardUnlessCardTypes,
                inputs: vec![player, allowed_types],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::ConstBool {
                out: include_attached_auras,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps,
                inputs: vec![target, include_attached_auras],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };

    let report = verify(&program, &NativeRegistry::default()).expect("typed M4-B actions");
    assert_eq!(report.continuation_count, 1);
    let draw = ActionKind::DrawRevealDiscardUnlessCardTypes.contract();
    assert_eq!(draw.inputs, &[ValueType::Player, ValueType::Int]);
    assert_eq!(draw.suspension, ActionSuspension::TypedContinuation);
    let linked = ActionKind::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps.contract();
    assert_eq!(linked.inputs, &[ValueType::Target, ValueType::Bool]);
    assert_eq!(linked.suspension, ActionSuspension::Never);
}

#[test]
fn typed_boolean_constants_feed_tap_actions() {
    let target = Register::new(0, ValueType::Target);
    let tapped = Register::new(1, ValueType::Bool);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::SetObjectTapped,
        )]),
        operations: vec![
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![target, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    let registry = NativeRegistry::default();
    assert!(verify(&program, &registry).is_ok());
    program.kind = ProgramKind::Replacement;
    assert!(verify(&program, &registry).is_ok());

    program.kind = ProgramKind::Resolution;
    let objects = Register::new(0, ValueType::ObjectSet);
    program.parameters[0] = objects;
    let Operation::ApplyAction { inputs, .. } = &mut program.operations[1] else {
        panic!("expected a tap action");
    };
    inputs[0] = objects;
    assert!(verify(&program, &registry).is_ok());

    program.kind = ProgramKind::TriggerResolution;
    assert!(verify(&program, &registry).is_ok());

    program.kind = ProgramKind::Replacement;
    assert_eq!(
        verify(&program, &registry).unwrap_err().kind,
        VerificationErrorKind::RegisterTypeMismatch
    );

    program.kind = ProgramKind::Resolution;
    program.parameters[0] = target;
    assert_eq!(
        verify(&program, &registry).unwrap_err().kind,
        VerificationErrorKind::RegisterTypeMismatch
    );
}
