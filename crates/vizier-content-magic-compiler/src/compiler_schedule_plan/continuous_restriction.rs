fn regeneration_prohibition_contribution(capture: CaptureSpec) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![capture],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::EmitContribution {
                kind: vizier_rules::ContributionKind::CantBeRegenerated,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    }
}
