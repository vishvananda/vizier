//! Canonical Magic Case trigger programs; solved remains a designation, not a counter.
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, QueryKind, RegionKind, Register,
    SelectorKind, ValueType,
};

#[must_use]
pub fn solve() -> Program {
    let source = Register::new(0, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: vec![],
        required_capabilities: [
            Capability::CoreAction(ActionKind::SolveCase),
            Capability::TargetValidation,
        ]
        .into(),
        operations: vec![
            Operation::ValidateTarget {
                target: source,
                target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
            },
            Operation::ApplyAction {
                kind: ActionKind::SolveCase,
                inputs: vec![source],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
#[must_use]
pub fn count_condition(types: u8, minimum: u32) -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let region = Register::new(2, ValueType::Region);
    let mask = Register::new(3, ValueType::Int);
    let all = Register::new(4, ValueType::ObjectSet);
    let yours = Register::new(5, ValueType::ObjectSet);
    let count = Register::new(6, ValueType::Int);
    let threshold = Register::new(7, ValueType::Int);
    let holds = Register::new(8, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source, controller],
        captures: vec![],
        required_capabilities: [Capability::CandidateSelection, Capability::RegionQuery].into(),
        operations: vec![
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: mask,
                value: i64::from(types),
            },
            Operation::Select {
                out: all,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![region, mask],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: yours,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![all, controller],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![yours],
            },
            Operation::ConstInt {
                out: threshold,
                value: i64::from(minimum),
            },
            Operation::CompareInt {
                out: holds,
                left: count,
                right: threshold,
                comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            },
            Operation::If {
                condition: holds,
                then_operations: vec![Operation::Return],
                else_operations: vec![Operation::Fail { code: 1 }],
            },
        ],
    }
}
#[must_use]
pub fn decode_count_condition(program: &Program) -> Option<(u8, u32)> {
    let Operation::ConstInt { value: types, .. } = program.operations.get(1)? else {
        return None;
    };
    let Operation::ConstInt { value: minimum, .. } = program.operations.get(5)? else {
        return None;
    };
    let types = u8::try_from(*types).ok()?;
    let minimum = u32::try_from(*minimum).ok()?;
    (types > 0 && types & !31 == 0 && *program == count_condition(types, minimum))
        .then_some((types, minimum))
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn count_decoder_refuses_changed_comparison_or_controller() {
        let original = super::count_condition(crate::PermanentType::Land.runtime_bit(), 7);
        assert_eq!(super::decode_count_condition(&original), Some((8, 7)));
        for mutation in 0..3 {
            let mut program = original.clone();
            match mutation {
                0 => {
                    if let vizier_rules::Operation::CompareInt { comparison, .. } =
                        &mut program.operations[6]
                    {
                        *comparison = vizier_rules::IntegerComparison::Equal;
                    }
                }
                1 => {
                    if let vizier_rules::Operation::Select { inputs, .. } =
                        &mut program.operations[3]
                    {
                        inputs.swap(0, 1);
                    }
                }
                _ => program.operations.push(vizier_rules::Operation::Return),
            }
            assert!(super::decode_count_condition(&program).is_none());
        }
    }
}
