use vizier_rules::{ContributionKind, Operation, Program, ProgramKind, QueryKind, ValueType};

use crate::{CharacteristicCount, StaticOperation};

pub(super) fn decode(program: &Program) -> Option<StaticOperation> {
    let (source, subject_count) = match program.parameters.as_slice() {
        [source] => (source, false),
        [source, subject]
            if source.value_type == ValueType::Object
                && subject.value_type == ValueType::Object
                && source != subject =>
        {
            (subject, true)
        }
        _ => return None,
    };
    let [
        Operation::ConstInt {
            out: selector,
            value: count_kind,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectCharacteristicCount,
            inputs: count_inputs,
        },
        Operation::ConstInt {
            out: power_factor,
            value: power,
        },
        Operation::ConstInt {
            out: toughness_factor,
            value: toughness,
        },
        Operation::CheckedMultiply {
            out: power_amount,
            left: power_count,
            right: power_coefficient,
        },
        Operation::CheckedMultiply {
            out: toughness_amount,
            left: toughness_count,
            right: toughness_coefficient,
        },
        Operation::EmitContribution {
            kind: ContributionKind::ModifyPowerToughness,
            inputs: contribution_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::ContinuousContribution
        && program.captures.is_empty()
        && source.value_type == ValueType::Object
        && matches!(
            CharacteristicCount::from_runtime_tag(*count_kind),
            Some(
                CharacteristicCount::SourceControllerBasicLandTypes
                    | CharacteristicCount::AllGraveyardCreatureCards
                    | CharacteristicCount::SourceControllerSwamps
                    | CharacteristicCount::SourceControllerArtifacts
                    | CharacteristicCount::SourceControllerCreatures
                    | CharacteristicCount::SourceControllerEnchantments
                    | CharacteristicCount::SourceControllerHandSize
                    | CharacteristicCount::AttachedAurasAndEquipment
                    | CharacteristicCount::OtherCreaturesSharingCreatureType
                    | CharacteristicCount::OtherControlledCreaturesSharingName
                    | CharacteristicCount::AttachedEquipment
                    | CharacteristicCount::OwnColors
                    | CharacteristicCount::OwnBushidoValue
                    | CharacteristicCount::OwnManaSymbols(_)
                    | CharacteristicCount::ControllerGraveyardManaSymbols(_)
                    | CharacteristicCount::ControllerPermanentManaSymbols(_)
                    | CharacteristicCount::SourceControllerGraveyardCreatureCards
                    | CharacteristicCount::SourceControllerGraveyardCards
            )
        )
        && [
            selector,
            count,
            power_factor,
            toughness_factor,
            power_amount,
            toughness_amount,
        ]
        .into_iter()
        .all(|register| register.value_type == ValueType::Int)
        && count_inputs.as_slice() == [*source, *selector]
        && *power_count == *count
        && *power_coefficient == *power_factor
        && *toughness_count == *count
        && *toughness_coefficient == *toughness_factor
        && contribution_inputs.as_slice() == [*power_amount, *toughness_amount])
    .then(|| StaticOperation::ModifyPowerToughnessByCount {
        subject_count,
        count: CharacteristicCount::from_runtime_tag(*count_kind).expect("validated count"),
        power: *power,
        toughness: *toughness,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use vizier_rules::{Capability, Register};

    #[test]
    fn decodes_subject_bushido_count_and_refuses_unknown_tags_and_wrong_input() {
        let source = Register::new(0, ValueType::Object);
        let subject = Register::new(1, ValueType::Object);
        let selector = Register::new(2, ValueType::Int);
        let count = Register::new(3, ValueType::Int);
        let power_factor = Register::new(4, ValueType::Int);
        let toughness_factor = Register::new(5, ValueType::Int);
        let power_amount = Register::new(6, ValueType::Int);
        let toughness_amount = Register::new(7, ValueType::Int);
        let mut program = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::ContinuousContribution,
            parameters: vec![source, subject],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::StateQuery]),
            operations: vec![
                Operation::ConstInt {
                    out: selector,
                    value: 63,
                },
                Operation::Query {
                    out: count,
                    kind: QueryKind::ObjectCharacteristicCount,
                    inputs: vec![subject, selector],
                },
                Operation::ConstInt {
                    out: power_factor,
                    value: 1,
                },
                Operation::ConstInt {
                    out: toughness_factor,
                    value: 1,
                },
                Operation::CheckedMultiply {
                    out: power_amount,
                    left: count,
                    right: power_factor,
                },
                Operation::CheckedMultiply {
                    out: toughness_amount,
                    left: count,
                    right: toughness_factor,
                },
                Operation::EmitContribution {
                    kind: ContributionKind::ModifyPowerToughness,
                    inputs: vec![power_amount, toughness_amount],
                },
                Operation::Return,
            ],
        };
        assert_eq!(
            decode(&program),
            Some(StaticOperation::ModifyPowerToughnessByCount {
                subject_count: true,
                count: CharacteristicCount::OwnBushidoValue,
                power: 1,
                toughness: 1,
            })
        );
        for tag in [62, 64, 255] {
            if let Operation::ConstInt { value, .. } = &mut program.operations[0] {
                *value = tag;
            }
            assert_eq!(decode(&program), None);
        }
        if let Operation::ConstInt { value, .. } = &mut program.operations[0] {
            *value = 63;
        }
        if let Operation::Query { inputs, .. } = &mut program.operations[1] {
            *inputs = vec![source, selector];
        }
        assert_eq!(decode(&program), None);
    }
}
