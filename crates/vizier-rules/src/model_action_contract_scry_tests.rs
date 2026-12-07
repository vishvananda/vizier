use std::collections::BTreeSet;

use crate::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, NativeRegistry, Operation, Program,
    ProgramKind, RegionKind, Register, ValueType, VerificationErrorKind, verify,
};

pub(super) fn scry_verifies_in_trigger_resolution_with_private_continuation() {
    let controller = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let count = Register::new(2, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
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
                kind: RegionKind::Library,
                owner: Some(controller),
            },
            Operation::ConstInt {
                out: count,
                value: 2,
            },
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                inputs: vec![controller, library, count, library],
                continuation_slot: Some(0),
                item_bound: 2,
            },
            Operation::Return,
        ],
    };
    let report = verify(&program, &NativeRegistry::default()).expect("trigger scry verifies");
    assert_eq!(report.continuation_count, 1);
    program.kind = ProgramKind::Resolution;
    verify(&program, &NativeRegistry::default()).expect("ordinary scry still verifies");
    program.kind = ProgramKind::ActivatedCost;
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("scry cannot be a cost")
            .kind,
        VerificationErrorKind::ActionProgramKindMismatch
    );
    program.kind = ProgramKind::TriggerResolution;
    program
        .required_capabilities
        .remove(&Capability::PlayerDecision);
    assert!(verify(&program, &NativeRegistry::default()).is_err());
}
