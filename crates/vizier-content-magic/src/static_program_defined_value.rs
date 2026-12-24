//! A characteristic-defining power and toughness whose value the
//! contribution's program supplies (rules 604.3 and 613.4a). The one
//! parameter is that value.

use vizier_rules::{ContributionKind, Operation, Program, ProgramKind, ValueType};

use crate::StaticOperation;

pub(super) fn decode(program: &Program) -> Option<StaticOperation> {
    let [value] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstBool {
            out: has_power,
            value: power_defined,
        },
        Operation::ConstInt {
            out: power_factor,
            value: factor,
        },
        Operation::ConstInt {
            out: power_fixed,
            value: fixed,
        },
        Operation::ConstBool {
            out: has_toughness,
            value: toughness_defined,
        },
        Operation::ConstInt {
            out: toughness_factor,
            value: factor_of_toughness,
        },
        Operation::ConstInt {
            out: toughness_fixed,
            value: fixed_of_toughness,
        },
        Operation::EmitContribution {
            kind: ContributionKind::DefinePowerToughnessByValue,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let emitted = [
        *value,
        *has_power,
        *power_factor,
        *power_fixed,
        *has_toughness,
        *toughness_factor,
        *toughness_fixed,
    ];
    (program.kind == ProgramKind::ContinuousContribution
        && program.captures.is_empty()
        && value.value_type == ValueType::Int
        && inputs.as_slice() == emitted
        && (*power_defined || *toughness_defined))
        .then(|| StaticOperation::DefinePowerToughnessByValue {
            power: power_defined.then_some((*factor, *fixed)),
            toughness: toughness_defined.then_some((*factor_of_toughness, *fixed_of_toughness)),
        })
}

/// `DefineCharacteristics`: the color mask, the choice and four subtype tags.
pub(super) fn decode_characteristics(program: &Program) -> Option<StaticOperation> {
    let [
        Operation::ConstInt {
            out: color_mask,
            value: colors,
        },
        Operation::ConstInt {
            out: chosen,
            value: choice,
        },
        Operation::ConstInt {
            out: first_type,
            value: first,
        },
        Operation::ConstInt {
            out: second_type,
            value: second,
        },
        Operation::ConstInt {
            out: third_type,
            value: third,
        },
        Operation::ConstInt {
            out: fourth_type,
            value: fourth,
        },
        Operation::EmitContribution {
            kind: ContributionKind::DefineCharacteristics,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if inputs.as_slice()
        != [
            *color_mask,
            *chosen,
            *first_type,
            *second_type,
            *third_type,
            *fourth_type,
        ]
    {
        return None;
    }
    let colors = u8::try_from(*colors).ok().filter(|mask| *mask < 32)?;
    let choice = match *choice {
        0 => None,
        tag => Some(DefinedChoice::from_tag(tag)?),
    };
    let mut subtypes = [None; 4];
    for (slot, tag) in subtypes.iter_mut().zip([first, second, third, fourth]) {
        if *tag != 0 {
            *slot = Some(crate::characteristic_subtype_name(*tag)?);
        }
    }
    let states = colors != 0 || choice.is_some() || subtypes.iter().any(Option::is_some);
    states.then_some(StaticOperation::DefineCharacteristics {
        colors,
        choice,
        subtypes,
    })
}

/// The choice that a defining ability repeats (rule 607.2d).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefinedChoice {
    Color,
    CreatureType,
    BasicLandType,
    /// No recorded choice: every creature type (rule 205.3m), stated without
    /// the changeling keyword.
    EveryCreatureType,
}

impl DefinedChoice {
    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::Color => 1,
            Self::CreatureType => 2,
            Self::BasicLandType => 3,
            Self::EveryCreatureType => 4,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::Color),
            2 => Some(Self::CreatureType),
            3 => Some(Self::BasicLandType),
            4 => Some(Self::EveryCreatureType),
            _ => None,
        }
    }
}
