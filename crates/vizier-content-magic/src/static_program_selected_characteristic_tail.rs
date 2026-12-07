use vizier_rules::{ContributionKind, Operation};

pub(super) fn has_card_type_change(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::EmitContribution {
                kind: ContributionKind::ChangeCardTypes,
                inputs,
            } if inputs.len() == 3
        )
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::has_card_type_change;
    use vizier_rules::{ContributionKind, Operation, Register, ValueType};

    pub(crate) fn recognizes_a_typed_card_type_change_in_the_selected_tail() {
        let card_types = Register::new(0, ValueType::Int);
        let type_change = Register::new(1, ValueType::Int);
        let subtype = Register::new(2, ValueType::Int);
        assert!(has_card_type_change(&[Operation::EmitContribution {
            kind: ContributionKind::ChangeCardTypes,
            inputs: vec![card_types, type_change, subtype],
        }]));
        assert!(!has_card_type_change(&[Operation::EmitContribution {
            kind: ContributionKind::GrantKeyword,
            inputs: vec![card_types],
        }]));
        assert!(!has_card_type_change(&[Operation::EmitContribution {
            kind: ContributionKind::ChangeCardTypes,
            inputs: vec![card_types],
        }]));
    }
}
