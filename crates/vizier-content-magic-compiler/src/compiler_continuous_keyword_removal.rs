pub(super) fn targeted_keyword_removal_resolution(
    amount: i64,
    keyword: crate::GrantedKeyword,
) -> Program {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let damage = Register::new(2, ValueType::Int);
    let keyword_value = Register::new(3, ValueType::Int);
    let duration = Register::new(4, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: target_value_effect_captures(KEYWORD_CAPTURE),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::DamageProposal,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: damage,
                value: amount,
            },
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage,
                inputs: vec![target, damage],
            },
            Operation::Capture {
                capture_tag: TARGET_CAPTURE,
                value: target,
            },
            Operation::ConstInt {
                out: keyword_value,
                value: keyword.runtime_tag(),
            },
            Operation::Capture {
                capture_tag: KEYWORD_CAPTURE,
                value: keyword_value,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
