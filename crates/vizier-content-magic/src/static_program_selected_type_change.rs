use vizier_rules::{ContributionKind, Operation, ValueType};

use super::super::{StaticOperation, StaticProgramError};
use crate::CardTypeChangeMode;

/// A subtype chosen for the source: the mode and whether it is a land type.
fn source_chosen(
    operations: &[Operation],
) -> Result<Option<(StaticOperation, usize)>, StaticProgramError> {
    let [
        Operation::ConstInt {
            out: mode_register,
            value: mode,
        },
        Operation::ConstInt {
            out: land_register,
            value: land,
        },
        Operation::EmitContribution {
            kind: ContributionKind::SourceChosenSubtype,
            inputs,
        },
        ..,
    ] = operations
    else {
        return Ok(None);
    };
    if inputs.as_slice() != [*mode_register, *land_register] {
        return Err(StaticProgramError);
    }
    let type_change = CardTypeChangeMode::from_runtime_tag(*mode).ok_or(StaticProgramError)?;
    let land = match (*land, type_change) {
        (
            0,
            CardTypeChangeMode::RetainExisting
            | CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
        ) => false,
        (1, CardTypeChangeMode::RetainExisting) => true,
        _ => return Err(StaticProgramError),
    };
    Ok(Some((
        StaticOperation::ChangeToSourceChosenSubtype { land, type_change },
        3,
    )))
}

pub(super) fn decode(
    operations: &[Operation],
) -> Result<Option<(StaticOperation, usize)>, StaticProgramError> {
    if let Some(decoded) = source_chosen(operations)? {
        return Ok(Some(decoded));
    }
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

    #[test]
    fn composed_subtype_clear_and_base_power_toughness_decode() {
        use vizier_rules::{CONTINUATION_VERSION, IR_VERSION, Program, ProgramKind};
        let types = Register::new(0, ValueType::Int);
        let mode = Register::new(1, ValueType::Int);
        let subtype = Register::new(2, ValueType::Int);
        let power = Register::new(3, ValueType::Int);
        let toughness = Register::new(4, ValueType::Int);
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::ContinuousContribution,
            parameters: vec![],
            captures: vec![],
            required_capabilities: std::collections::BTreeSet::default(),
            operations: vec![
                Operation::ConstInt {
                    out: types,
                    value: 0,
                },
                Operation::ConstInt {
                    out: mode,
                    value: CardTypeChangeMode::ClearCreatureSubtypes.runtime_tag(),
                },
                Operation::ConstInt {
                    out: subtype,
                    value: -1,
                },
                Operation::EmitContribution {
                    kind: ContributionKind::ChangeCardTypes,
                    inputs: vec![types, mode, subtype],
                },
                Operation::ConstInt {
                    out: power,
                    value: 3,
                },
                Operation::ConstInt {
                    out: toughness,
                    value: 3,
                },
                Operation::EmitContribution {
                    kind: ContributionKind::SetBasePowerToughness,
                    inputs: vec![power, toughness],
                },
                Operation::Return,
            ],
        };
        assert_eq!(
            crate::decode_static_operations(&program).unwrap(),
            vec![
                StaticOperation::ChangeSelectedCardTypes {
                    card_types: [None; 4],
                    subtype: None,
                    type_change: CardTypeChangeMode::ClearCreatureSubtypes,
                },
                StaticOperation::SetConstantBasePowerToughness {
                    power: 3,
                    toughness: 3
                },
            ]
        );
        let mut invalid = program;
        invalid.operations[6] = Operation::EmitContribution {
            kind: ContributionKind::SetBasePowerToughness,
            inputs: vec![toughness, power],
        };
        assert!(crate::decode_static_operations(&invalid).is_err());
    }

    #[test]
    fn clear_creature_subtypes_requires_canonical_operands() {
        use vizier_rules::{ContributionKind, Operation, Register, ValueType};
        let types = Register::new(0, ValueType::Int);
        let mode = Register::new(1, ValueType::Int);
        let subtype = Register::new(2, ValueType::Int);
        let operations = |mask, mode_tag, subtype_tag| {
            vec![
                Operation::ConstInt {
                    out: types,
                    value: mask,
                },
                Operation::ConstInt {
                    out: mode,
                    value: mode_tag,
                },
                Operation::ConstInt {
                    out: subtype,
                    value: subtype_tag,
                },
                Operation::EmitContribution {
                    kind: ContributionKind::ChangeCardTypes,
                    inputs: vec![types, mode, subtype],
                },
            ]
        };
        let clear = CardTypeChangeMode::ClearCreatureSubtypes.runtime_tag();
        assert_eq!(
            decode(&operations(0, clear, -1)).unwrap(),
            Some((
                StaticOperation::ChangeSelectedCardTypes {
                    card_types: [None; 4],
                    subtype: None,
                    type_change: CardTypeChangeMode::ClearCreatureSubtypes,
                },
                4
            ))
        );
        let creature = i64::from(PermanentType::Creature.runtime_bit());
        let subtype_tag = crate::characteristic_subtype_tag("Insect").unwrap();
        for invalid in [
            operations(creature, clear, -1),
            operations(0, clear, subtype_tag),
            operations(0, 999, -1),
        ] {
            assert!(decode(&invalid).is_err());
        }
        let mut wrong_inputs = operations(0, clear, -1);
        wrong_inputs[3] = Operation::EmitContribution {
            kind: ContributionKind::ChangeCardTypes,
            inputs: vec![mode, types, subtype],
        };
        assert!(decode(&wrong_inputs).is_err());
    }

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
        assert_eq!(
            CardTypeChangeMode::from_runtime_tag(4),
            Some(CardTypeChangeMode::ClearCreatureSubtypes)
        );
        assert_eq!(
            CardTypeChangeMode::from_runtime_tag(5),
            Some(CardTypeChangeMode::RemoveSubtype)
        );
        assert_eq!(
            CardTypeChangeMode::from_runtime_tag(6),
            Some(CardTypeChangeMode::AllCreatureSubtypes)
        );
        assert_eq!(
            CardTypeChangeMode::from_runtime_tag(7),
            Some(CardTypeChangeMode::RemoveCardTypes)
        );
        assert_eq!(
            CardTypeChangeMode::from_runtime_tag(8),
            Some(CardTypeChangeMode::ClearSubtypesOfCardType)
        );
        assert_eq!(CardTypeChangeMode::from_runtime_tag(9), None);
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
        let past_the_table = (1..=i64::from(u16::MAX))
            .find(|tag| crate::characteristic_subtype_name(*tag).is_none())
            .unwrap();
        assert!(decode(&operations(0, past_the_table)).is_err());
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
