#[cfg(test)]
pub(super) mod tests {
    use super::super::aura::decode;
    use crate::{GrantedKeyword, StaticOperation};
    use vizier_rules::{ContributionKind, Operation, Register, ValueType};

    pub(crate) fn decodes_selected_keyword_loss_without_a_capture() {
        let keyword = Register::new(0, ValueType::Int);
        let operations = [
            Operation::ConstInt {
                out: keyword,
                value: GrantedKeyword::Flying.runtime_tag(),
            },
            Operation::EmitContribution {
                kind: ContributionKind::RemoveKeyword,
                inputs: vec![keyword],
            },
            Operation::Return,
        ];
        assert_eq!(
            decode(&operations).unwrap(),
            Some((
                StaticOperation::RemoveSelectedKeyword(GrantedKeyword::Flying),
                2,
            ))
        );

        let mut malformed = operations;
        malformed[1] = Operation::EmitContribution {
            kind: ContributionKind::RemoveKeyword,
            inputs: Vec::new(),
        };
        assert!(decode(&malformed).is_err());
        let mut unknown = malformed.clone();
        unknown[0] = Operation::ConstInt {
            out: keyword,
            value: i64::MAX,
        };
        unknown[1] = Operation::EmitContribution {
            kind: ContributionKind::RemoveKeyword,
            inputs: vec![keyword],
        };
        assert!(decode(&unknown).is_err());
        unknown[0] = Operation::ConstInt {
            out: Register::new(0, ValueType::Bool),
            value: 1,
        };
        assert!(decode(&unknown).is_err());
    }
}
