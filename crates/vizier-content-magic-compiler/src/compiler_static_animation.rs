pub(super) fn static_animate_basic_land_program(
    power: i64,
    toughness: i64,
    color: Option<ManaColor>,
) -> Program {
    crate::compiler_effects::constant_contribution_program(
        vec![power, toughness, color.map_or(-1, |color| color as i64)],
        ContributionKind::Animate,
    )
}
pub(super) fn static_animate_noncreature_artifact_mana_value_program(
    continues_until_end_of_turn_after_source_leaves: bool,
) -> Program {
    let object = Register::new(0, ValueType::Object);
    let mana_value = Register::new(1, ValueType::Int);
    let lingers = Register::new(2, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::Query {
                out: mana_value,
                kind: QueryKind::ObjectManaValue,
                inputs: vec![object],
            },
            Operation::ConstBool {
                out: lingers,
                value: continues_until_end_of_turn_after_source_leaves,
            },
            Operation::EmitContribution {
                kind: ContributionKind::AnimateNoncreatureArtifactManaValue,
                inputs: vec![mana_value, lingers],
            },
            Operation::Return,
        ],
    }
}
