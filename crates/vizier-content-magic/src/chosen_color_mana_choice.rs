//! A fixed output or the color recorded on this source, chosen at activation.
use crate::{MANA_KINDS, ManaKind};
use vizier_rules::{
    ActionKind, Capability, IntegerComparison, Operation, Program, ProgramKind, QueryKind,
    Register, ValueType,
};

#[must_use]
pub fn program(fixed: ManaKind) -> Program {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(2, ValueType::Object);
    let selected = Register::new(1, ValueType::Int);
    let color = Register::new(3, ValueType::Int);
    let fixed_kind = Register::new(4, ValueType::Int);
    let is_fixed = Register::new(5, ValueType::Bool);
    let is_chosen = Register::new(6, ValueType::Bool);
    let absent = Register::new(7, ValueType::Int);
    let has_color = Register::new(8, ValueType::Bool);
    let amount = Register::new(9, ValueType::Int);
    let produce = vec![
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs: vec![player, selected, amount],
            continuation_slot: None,
            item_bound: 1,
        },
    ];
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ActivatedCost,
        parameters: vec![player, selected, source],
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::AddResource),
        ]
        .into(),
        operations: vec![
            Operation::Query {
                out: color,
                kind: QueryKind::ObjectChosenColor,
                inputs: vec![source],
            },
            Operation::ConstInt {
                out: fixed_kind,
                value: crate::mana_kind_program_tag(fixed),
            },
            Operation::CompareInt {
                out: is_fixed,
                left: selected,
                right: fixed_kind,
                comparison: IntegerComparison::Equal,
            },
            Operation::If {
                condition: is_fixed,
                then_operations: produce.clone(),
                else_operations: vec![
                    Operation::ConstInt {
                        out: absent,
                        value: crate::mana_kind_program_tag(ManaKind::Colorless),
                    },
                    Operation::CompareInt {
                        out: has_color,
                        left: color,
                        right: absent,
                        comparison: IntegerComparison::NotEqual,
                    },
                    Operation::If {
                        condition: has_color,
                        then_operations: vec![
                            Operation::CompareInt {
                                out: is_chosen,
                                left: selected,
                                right: color,
                                comparison: IntegerComparison::Equal,
                            },
                            Operation::If {
                                condition: is_chosen,
                                then_operations: produce,
                                else_operations: Vec::new(),
                            },
                        ],
                        else_operations: Vec::new(),
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

/// Refuse extra effects as well as malformed guards before using this shape.
#[must_use]
pub fn decode(candidate: &Program) -> Option<ManaKind> {
    // These exact structural patterns are immutable. Rebuilding six complete
    // programs for every ordinary mana ability only adds allocation traffic.
    static PATTERNS: std::sync::OnceLock<[Program; MANA_KINDS.len()]> = std::sync::OnceLock::new();
    PATTERNS
        .get_or_init(|| MANA_KINDS.map(program))
        .iter()
        .zip(MANA_KINDS)
        .find_map(|(pattern, kind)| (pattern == candidate).then_some(kind))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn choice_program_verifies_round_trips_and_refuses_extra_effects() {
        for fixed in MANA_KINDS {
            let mut candidate = program(fixed);
            vizier_rules::verify(&candidate, &vizier_rules::NativeRegistry::default()).unwrap();
            assert_eq!(decode(&candidate), Some(fixed));
            candidate
                .operations
                .insert(4, candidate.operations[0].clone());
            assert_eq!(decode(&candidate), None);
        }
    }
}
