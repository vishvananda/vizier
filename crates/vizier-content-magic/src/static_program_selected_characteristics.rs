use vizier_rules::{ContributionKind, Operation, ValueType};

use super::{StaticOperation, StaticProgramError};
#[cfg(test)]
use crate::{CardTypeChangeMode, PermanentType};

pub(super) fn decode(
    operations: &[Operation],
) -> Result<Option<(StaticOperation, usize)>, StaticProgramError> {
    if let Some(decoded) = super::type_change::decode(operations)? {
        return Ok(Some(decoded));
    }
    if let Some(decoded) = super::super::artifact_animation::decode_ability_removal(operations)? {
        return Ok(Some(decoded));
    }
    Ok(decode_card_name(operations))
}

fn decode_card_name(operations: &[Operation]) -> Option<(StaticOperation, usize)> {
    let [
        Operation::ConstInt {
            out: first_register,
            value: first,
        },
        Operation::ConstInt {
            out: second_register,
            value: second,
        },
        Operation::ConstInt {
            out: third_register,
            value: third,
        },
        Operation::ConstInt {
            out: fourth_register,
            value: fourth,
        },
        Operation::EmitContribution {
            kind: ContributionKind::SetCardName,
            inputs,
        },
        ..,
    ] = operations
    else {
        return None;
    };
    let registers = [
        first_register,
        second_register,
        third_register,
        fourth_register,
    ];
    if registers
        .iter()
        .enumerate()
        .any(|(index, register)| registers[index + 1..].contains(register))
        || registers
            .iter()
            .any(|register| register.value_type != ValueType::Int)
        || inputs.as_slice() != registers.map(|register| *register)
    {
        return None;
    }
    let hash = crate::card_name_hash_from_words([*first, *second, *third, *fourth]);
    Some((StaticOperation::SetCardName(hash), 5))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_rules::Register;

    pub(crate) fn decodes_selected_card_type_replacement_without_a_capture() {
        let card_types = Register::new(0, ValueType::Int);
        let type_change = Register::new(1, ValueType::Int);
        let subtype = Register::new(2, ValueType::Int);
        let operations = [
            Operation::ConstInt {
                out: card_types,
                value: i64::from(PermanentType::Creature.runtime_bit()),
            },
            Operation::ConstInt {
                out: type_change,
                value: CardTypeChangeMode::Replace.runtime_tag(),
            },
            Operation::ConstInt {
                out: subtype,
                value: crate::rules_text::characteristic_subtype_tag("Frog").unwrap(),
            },
            Operation::EmitContribution {
                kind: ContributionKind::ChangeCardTypes,
                inputs: vec![card_types, type_change, subtype],
            },
            Operation::Return,
        ];
        assert!(matches!(
            decode(&operations).unwrap(),
            Some((
                StaticOperation::ChangeSelectedCardTypes {
                    card_types: [Some(PermanentType::Creature), None, None, None],
                    subtype: Some("Frog"),
                    type_change: CardTypeChangeMode::Replace,
                },
                4
            ))
        ));
    }

    pub(crate) fn decodes_selected_ability_removal() {
        let lingering = Register::new(0, ValueType::Bool);
        let operations = [
            Operation::ConstBool {
                out: lingering,
                value: false,
            },
            Operation::EmitContribution {
                kind: ContributionKind::RemoveAllAbilities,
                inputs: vec![lingering],
            },
            Operation::Return,
        ];
        assert!(matches!(
            decode(&operations).unwrap(),
            Some((
                StaticOperation::RemoveAllAbilities {
                    continues_until_end_of_turn_after_source_leaves: false,
                },
                2
            ))
        ));
    }
    pub(crate) fn selected_card_type_change_decodes_replacement_and_subtype() {
        let types = Register::new(0, ValueType::Int);
        let mode = Register::new(1, ValueType::Int);
        let subtype = Register::new(2, ValueType::Int);
        let operations = [
            Operation::ConstInt {
                out: types,
                value: i64::from(crate::PermanentType::Creature.runtime_bit()),
            },
            Operation::ConstInt {
                out: mode,
                value: 0,
            },
            Operation::ConstInt {
                out: subtype,
                value: crate::characteristic_subtype_tag("Citizen").unwrap(),
            },
            Operation::EmitContribution {
                kind: ContributionKind::ChangeCardTypes,
                inputs: vec![types, mode, subtype],
            },
        ];
        assert_eq!(
            decode(&operations),
            Ok(Some((
                StaticOperation::ChangeSelectedCardTypes {
                    card_types: [Some(crate::PermanentType::Creature), None, None, None],
                    subtype: Some("Citizen"),
                    type_change: CardTypeChangeMode::Replace,
                },
                4,
            )))
        );
    }

    pub(crate) fn selected_name_decoder_requires_all_four_ordered_hash_words() {
        let registers = [0, 1, 2, 3].map(|index| Register::new(index, ValueType::Int));
        let words = [0x0102_0304_0506_0708_i64, 2, 3, 4];
        let operations = [
            Operation::ConstInt {
                out: registers[0],
                value: words[0],
            },
            Operation::ConstInt {
                out: registers[1],
                value: words[1],
            },
            Operation::ConstInt {
                out: registers[2],
                value: words[2],
            },
            Operation::ConstInt {
                out: registers[3],
                value: words[3],
            },
            Operation::EmitContribution {
                kind: ContributionKind::SetCardName,
                inputs: registers.to_vec(),
            },
        ];
        let mut reordered = operations.clone();
        if let Operation::EmitContribution { inputs, .. } = &mut reordered[4] {
            inputs.swap(0, 1);
        }
        assert_eq!(decode(&reordered), Ok(None));
        let mut aliased = operations.clone();
        if let Operation::ConstInt { out, .. } = &mut aliased[1] {
            *out = registers[0];
        }
        if let Operation::EmitContribution { inputs, .. } = &mut aliased[4] {
            inputs[1] = registers[0];
        }
        assert_eq!(decode(&aliased), Ok(None));
        assert_eq!(decode(&operations[..4]), Ok(None));
        let (operation, consumed) = decode(&operations).unwrap().unwrap();
        let StaticOperation::SetCardName(hash) = operation else {
            panic!("decoded name operation");
        };
        assert_eq!(consumed, 5);
        for (word, bytes) in words.into_iter().zip(hash.0.as_chunks::<8>().0) {
            assert_eq!(*bytes, word.to_le_bytes());
        }
    }
}
