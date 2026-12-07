use vizier_rules::{ContributionKind, Operation, ValueType};

use super::super::{StaticOperation, StaticProgramError};

pub(super) fn decode(
    operations: &[Operation],
) -> Result<Option<(StaticOperation, usize)>, StaticProgramError> {
    let [
        Operation::ConstInt {
            out: card_types_register,
            value: card_type_mask,
        },
        Operation::ConstInt {
            out: type_change_register,
            value: type_change,
        },
        Operation::ConstInt {
            out: subtype_register,
            value: subtype,
        },
        Operation::EmitContribution {
            kind: ContributionKind::ChangeCardTypes,
            inputs,
        },
        ..,
    ] = operations
    else {
        return Ok(None);
    };
    if [card_types_register, type_change_register, subtype_register]
        .iter()
        .any(|register| register.value_type != ValueType::Int)
        || inputs.as_slice()
            != [
                *card_types_register,
                *type_change_register,
                *subtype_register,
            ]
    {
        return Err(StaticProgramError);
    }
    let (card_types, subtype, type_change) =
        super::super::type_change::decode_operands(*card_type_mask, *subtype, *type_change)?;
    Ok(Some((
        StaticOperation::ChangeSelectedCardTypes {
            card_types,
            subtype,
            type_change,
        },
        4,
    )))
}

#[cfg(test)]
pub(super) mod tests {
    use super::decode;
    use crate::{CardTypeChangeMode, PermanentType, StaticOperation};
    use vizier_rules::{ContributionKind, Operation, Register, ValueType};

    pub(crate) fn decodes_selected_replacement_card_types_and_subtype() {
        decodes_basic_land_subtype_replacement();
        let card_types = Register::new(0, ValueType::Int);
        let type_change = Register::new(1, ValueType::Int);
        let subtype = Register::new(2, ValueType::Int);
        let insect = crate::characteristic_subtype_tag("Insect").unwrap();
        let operations = [
            Operation::ConstInt {
                out: card_types,
                value: i64::from(
                    PermanentType::Artifact.runtime_bit() | PermanentType::Creature.runtime_bit(),
                ),
            },
            Operation::ConstInt {
                out: type_change,
                value: CardTypeChangeMode::Replace.runtime_tag(),
            },
            Operation::ConstInt {
                out: subtype,
                value: insect,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ChangeCardTypes,
                inputs: vec![card_types, type_change, subtype],
            },
        ];

        assert_eq!(
            decode(&operations).unwrap(),
            Some((
                StaticOperation::ChangeSelectedCardTypes {
                    card_types: [
                        Some(PermanentType::Artifact),
                        Some(PermanentType::Creature),
                        None,
                        None,
                    ],
                    subtype: Some("Insect"),
                    type_change: CardTypeChangeMode::Replace,
                },
                4,
            ))
        );
    }

    pub(crate) fn rejects_unknown_card_type_bits_and_subtype_tags() {
        let card_types = Register::new(0, ValueType::Int);
        let type_change = Register::new(1, ValueType::Int);
        let subtype = Register::new(2, ValueType::Int);
        let operations = |mask, subtype_tag| {
            vec![
                Operation::ConstInt {
                    out: card_types,
                    value: mask,
                },
                Operation::ConstInt {
                    out: type_change,
                    value: CardTypeChangeMode::Replace.runtime_tag(),
                },
                Operation::ConstInt {
                    out: subtype,
                    value: subtype_tag,
                },
                Operation::EmitContribution {
                    kind: ContributionKind::ChangeCardTypes,
                    inputs: vec![card_types, type_change, subtype],
                },
            ]
        };

        assert_eq!(CardTypeChangeMode::Replace.runtime_tag(), 0);
        assert_eq!(CardTypeChangeMode::RetainExisting.runtime_tag(), 1);
        assert_eq!(
            CardTypeChangeMode::from_runtime_tag(2),
            Some(CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes)
        );
        assert_eq!(
            CardTypeChangeMode::from_runtime_tag(3),
            Some(CardTypeChangeMode::ReplaceLandSubtypes)
        );
        assert_eq!(CardTypeChangeMode::from_runtime_tag(4), None);
        for (mask, subtype, valid) in [
            (PermanentType::Land.runtime_bit(), "Mountain", true),
            (PermanentType::Land.runtime_bit(), "Island", true),
            (PermanentType::Creature.runtime_bit(), "Mountain", false),
            (PermanentType::Land.runtime_bit(), "Treefolk", false),
        ] {
            assert_eq!(
                super::super::super::type_change::decode_operands(
                    i64::from(mask),
                    crate::characteristic_subtype_tag(subtype).unwrap(),
                    3
                )
                .is_ok(),
                valid
            );
        }
        assert_eq!(CardTypeChangeMode::from_runtime_tag(-1), None);
        assert!(decode(&operations(0b1_0000, -1)).is_ok());
        assert!(decode(&operations(0b10_0000, -1)).is_err());
        assert!(decode(&operations(0b1_1111, -1)).is_err());
        assert!(decode(&operations(0, 35)).is_err());
        assert!(decode(&operations(0, 999_999)).is_err());
    }

    fn decodes_basic_land_subtype_replacement() {
        let card_types = Register::new(0, ValueType::Int);
        let type_change = Register::new(1, ValueType::Int);
        let subtype = Register::new(2, ValueType::Int);
        let forest = crate::characteristic_subtype_tag("Forest").unwrap();
        let operations = [
            Operation::ConstInt {
                out: card_types,
                value: i64::from(PermanentType::Land.runtime_bit()),
            },
            Operation::ConstInt {
                out: type_change,
                value: CardTypeChangeMode::Replace.runtime_tag(),
            },
            Operation::ConstInt {
                out: subtype,
                value: forest,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ChangeCardTypes,
                inputs: vec![card_types, type_change, subtype],
            },
        ];

        assert_eq!(
            decode(&operations).unwrap(),
            Some((
                StaticOperation::ChangeSelectedCardTypes {
                    card_types: [Some(PermanentType::Land), None, None, None],
                    subtype: Some("Forest"),
                    type_change: CardTypeChangeMode::Replace,
                },
                4,
            ))
        );
    }
}
