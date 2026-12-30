//! Recognition of the read-only condition on an escaped source's entry.
use vizier_rules::{
    Capability, ObjectPredicate, ObjectStateFact, Operation, Program, ProgramKind, QueryKind,
    ValueType,
};

/// Recognize the compiler's bounded test of whether the entering source escaped.
/// The caller must also establish that the condition belongs to the source's
/// own entry replacement; the program alone does not identify its frame.
#[must_use]
pub fn escaped_entry_condition(program: &Program) -> bool {
    let [source, controller] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::AsObjectSet {
            out: singleton,
            input,
        },
        Operation::SelectMatching {
            out: matched,
            objects,
            predicate: ObjectPredicate::State(ObjectStateFact::Escaped),
            inputs: filter_inputs,
            maximum: 1,
        },
        Operation::Query {
            out: holds,
            kind: QueryKind::ObjectInSet,
            inputs: query_inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };

    let registers = [source, controller, holds, singleton, matched];
    program.version == vizier_rules::IR_VERSION
        && program.continuation_version == vizier_rules::CONTINUATION_VERSION
        && program.kind == ProgramKind::TriggerCondition
        && program.captures.is_empty()
        && program.required_capabilities
            == [Capability::StateQuery, Capability::CandidateSelection].into()
        && source.value_type == ValueType::Object
        && controller.value_type == ValueType::Player
        && singleton.value_type == ValueType::ObjectSet
        && matched.value_type == ValueType::ObjectSet
        && holds.value_type == ValueType::Bool
        && registers.iter().enumerate().all(|(index, register)| {
            registers[..index]
                .iter()
                .all(|earlier| earlier.index != register.index)
        })
        && input == source
        && objects == singleton
        && filter_inputs.is_empty()
        && query_inputs.as_slice() == [*source, *matched]
        && condition == holds
        && then_operations.is_empty()
        && matches!(else_operations.as_slice(), [Operation::Fail { code: 1 }])
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_rules::Register;

    fn condition() -> Program {
        let source = Register::new(0, ValueType::Object);
        let controller = Register::new(1, ValueType::Player);
        let holds = Register::new(2, ValueType::Bool);
        let singleton = Register::new(3, ValueType::ObjectSet);
        let matched = Register::new(4, ValueType::ObjectSet);
        Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::TriggerCondition,
            parameters: vec![source, controller],
            captures: Vec::new(),
            required_capabilities: [Capability::StateQuery, Capability::CandidateSelection].into(),
            operations: vec![
                Operation::AsObjectSet {
                    out: singleton,
                    input: source,
                },
                Operation::SelectMatching {
                    out: matched,
                    objects: singleton,
                    predicate: ObjectPredicate::State(ObjectStateFact::Escaped),
                    inputs: Vec::new(),
                    maximum: 1,
                },
                Operation::Query {
                    out: holds,
                    kind: QueryKind::ObjectInSet,
                    inputs: vec![source, matched],
                },
                Operation::If {
                    condition: holds,
                    then_operations: Vec::new(),
                    else_operations: vec![Operation::Fail { code: 1 }],
                },
                Operation::Return,
            ],
        }
    }

    #[test]
    fn accepts_only_the_bounded_source_test() {
        assert!(escaped_entry_condition(&condition()));

        let mut cases = Vec::new();
        let mut p = condition();
        p.kind = ProgramKind::Resolution;
        cases.push(p);
        let mut p = condition();
        p.parameters.swap(0, 1);
        cases.push(p);
        let mut p = condition();
        if let Operation::AsObjectSet { input, .. } = &mut p.operations[0] {
            *input = Register::new(9, ValueType::Object);
        }
        cases.push(p);
        let mut p = condition();
        if let Operation::SelectMatching { predicate, .. } = &mut p.operations[1] {
            *predicate = ObjectPredicate::State(ObjectStateFact::Commander);
        }
        cases.push(p);
        let mut p = condition();
        if let Operation::SelectMatching { maximum, .. } = &mut p.operations[1] {
            *maximum = 2;
        }
        cases.push(p);
        let mut p = condition();
        if let Operation::SelectMatching { inputs, .. } = &mut p.operations[1] {
            inputs.push(Register::new(0, ValueType::Object));
        }
        cases.push(p);
        let mut p = condition();
        if let Operation::Query { inputs, .. } = &mut p.operations[2] {
            inputs.swap(0, 1);
        }
        cases.push(p);
        let mut p = condition();
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = &mut p.operations[3]
        {
            std::mem::swap(then_operations, else_operations);
        }
        cases.push(p);
        let mut p = condition();
        if let Operation::If { condition, .. } = &mut p.operations[3] {
            *condition = Register::new(7, ValueType::Bool);
        }
        cases.push(p);
        let mut p = condition();
        p.operations.push(Operation::Return);
        cases.push(p);
        let mut p = condition();
        p.required_capabilities.insert(Capability::PlayerDecision);
        cases.push(p);
        let mut p = condition();
        p.parameters[1].index = p.parameters[0].index;
        cases.push(p);
        for program in cases {
            assert!(!escaped_entry_condition(&program), "accepted {program:?}");
        }
    }
}
