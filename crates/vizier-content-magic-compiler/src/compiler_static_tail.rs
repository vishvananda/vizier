pub(super) fn static_remove_all_abilities_program(
    continues_until_end_of_turn_after_source_leaves: bool,
) -> Program {
    let lingers = Register::new(0, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstBool {
                out: lingers,
                value: continues_until_end_of_turn_after_source_leaves,
            },
            Operation::EmitContribution {
                kind: ContributionKind::RemoveAllAbilities,
                inputs: vec![lingers],
            },
            Operation::Return,
        ],
    }
}

include!("compiler_static_combat_tail.rs");

#[cfg(test)]
#[path = "compiler_static_tests.rs"]
mod tests;
