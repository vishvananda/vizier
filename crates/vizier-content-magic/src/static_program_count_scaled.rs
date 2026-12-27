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
