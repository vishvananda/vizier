pub(super) fn static_protection_from_color_program(
    color: ManaColor,
    source_attachment_exempt: bool,
) -> Program {
    let color_register = Register::new(0, ValueType::Int);
    let exemption_register = Register::new(1, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: color_register,
                value: color as i64,
            },
            Operation::ConstBool {
                out: exemption_register,
                value: source_attachment_exempt,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ProtectionFromColor,
                inputs: vec![color_register, exemption_register],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn static_blockable_only_by_walls_program() -> Program {
    crate::compiler_effects::constant_restriction_program(
        Vec::new(),
        RestrictionKind::BlockableOnlyByWalls,
    )
}

pub(super) fn static_must_be_blocked_by_all_able_program() -> Program {
    crate::compiler_effects::constant_restriction_program(
        Vec::new(),
        RestrictionKind::MustBeBlockedByAllAble,
    )
}

pub(super) fn static_can_attack_as_though_no_defender_program() -> Program {
    crate::compiler_effects::constant_restriction_program(
        Vec::new(),
        RestrictionKind::CanAttackAsThoughNoDefender,
    )
}
