use std::fmt;

use vizier_rules::{Operation, Program, ProgramKind, RestrictionKind};

use crate::{ManaColor, PermanentType, StaticObjectRelation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticActivatedAbilityTargetRelation {
    Any,
    TargetsSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticActivatedAbilityFilter {
    Any,
    Equip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticActivatedAbilitySelector {
    pub color: Option<ManaColor>,
    pub permanent_type: PermanentType,
    pub object_relation: StaticObjectRelation,
    pub target_relation: StaticActivatedAbilityTargetRelation,
    pub ability_filter: StaticActivatedAbilityFilter,
}

impl StaticActivatedAbilitySelector {
    #[must_use]
    pub fn runtime_operands(self) -> [i64; 5] {
        [
            self.color
                .map_or(-1, |color| i64::from(color.runtime_bit())),
            i64::from(self.permanent_type.runtime_bit()),
            match self.object_relation {
                StaticObjectRelation::Any => 1,
                StaticObjectRelation::AttachedToSource => 4,
                StaticObjectRelation::Source
                | StaticObjectRelation::OtherThanSource
                | StaticObjectRelation::Nontoken
                | StaticObjectRelation::OtherNontokenThanSource
                | StaticObjectRelation::CardsInSourceControllerGraveyard
                | StaticObjectRelation::ChosenCreatureType
                | StaticObjectRelation::PairedWithSource
                | StaticObjectRelation::EnchantedByAnyAura
                | StaticObjectRelation::SpellsCastBySourceController(_) => 0,
            },
            match self.target_relation {
                StaticActivatedAbilityTargetRelation::Any => 0,
                StaticActivatedAbilityTargetRelation::TargetsSource => 1,
            },
            match self.ability_filter {
                StaticActivatedAbilityFilter::Any => 0,
                StaticActivatedAbilityFilter::Equip => 1,
            },
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticGenericCostModification {
    Increase(u32),
    IncreaseColored {
        color: ManaColor,
        amount: u32,
    },
    Reduce {
        amount: u32,
        minimum_total_mana: u32,
    },
}

impl StaticGenericCostModification {
    #[must_use]
    pub fn runtime_operands(self) -> [i64; 3] {
        match self {
            Self::Increase(amount) => [1, i64::from(amount), 0],
            Self::IncreaseColored { .. } => {
                unreachable!("colored spell cost modification is not an activated modifier")
            }
            Self::Reduce {
                amount,
                minimum_total_mana,
            } => [2, i64::from(amount), i64::from(minimum_total_mana)],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticCostModifier {
    MorphCostIncrease {
        generic: u32,
    },
    Spell {
        color: ManaColor,
        generic: u32,
    },
    InstantSorcerySpellReduction {
        generic: u32,
    },
    SpellReduction {
        generic: u32,
    },
    SpellChosenCardTypeReduction {
        generic: u32,
    },
    SelfSpellReductionIfOpponentCounters {
        generic: u32,
        condition: crate::OpponentCounterThreshold,
    },
    SelfSpellReductionPerGraveyardCreature {
        generic: u32,
    },
    SelfSpellReductionPerPartyCreature {
        generic: u32,
    },
    SelfSpellReductionPerControlledColor {
        generic: u32,
    },
    SelfSpellReductionIfBargained {
        generic: u32,
    },
    SelfSpellReductionIfControllerAttacked {
        generic: u32,
    },
    SelfSpellReductionIfTargetsTappedCreature {
        generic: u32,
    },
    SpellTargetReduction {
        generic: u32,
    },
    SpellColored {
        spell_color: ManaColor,
        color: ManaColor,
        amount: u32,
    },
    ActivatedAbility {
        selector: StaticActivatedAbilitySelector,
        modification: StaticGenericCostModification,
    },
    ControllerNonmanaActivationReduction {
        generic: u32,
    },
    SpellSacrificeSwampPerBlackManaSymbol,
    ActivatedAbilitySacrificeSwampPerBlackManaSymbol,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticCostModifierError;

impl fmt::Display for StaticCostModifierError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid static cost-modifier program")
    }
}

impl std::error::Error for StaticCostModifierError {}

/// Decodes a canonical verified static cost-modifier program.
///
/// # Errors
///
/// Returns an error unless the program has a registered fixed-arity shape and
/// positive generic modification.
pub fn decode_static_cost_modifier(
    program: &Program,
) -> Result<StaticCostModifier, StaticCostModifierError> {
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
    {
        return Err(StaticCostModifierError);
    }
    crate::static_cost_graveyard::decode_cost(program)
        .or_else(|_| crate::party::decode_cost(program))
        .or_else(|_| crate::vivid::decode_cost(program))
        .or_else(|_| crate::static_cost_bargain::decode(program))
        .or_else(|_| crate::static_cost_raid::decode(program))
        .or_else(|_| crate::static_cost_tapped_target::decode(program))
        .or_else(|_| crate::static_cost_chosen_card_type::decode(program))
        .or_else(|_| decode_colored_spell(program))
        .or_else(|_| crate::static_cost_opponent_counters::decode(program))
        .or_else(|_| crate::static_cost_instant_sorcery::decode(program))
        .or_else(|_| decode_spell(program))
        .or_else(|_| decode_morph_cost_increase(program))
        .or_else(|_| decode_activated_ability(program))
        .or_else(|_| decode_nonmana_activation_reduction(program))
}

fn decode_nonmana_activation_reduction(
    program: &Program,
) -> Result<StaticCostModifier, StaticCostModifierError> {
    let [
        Operation::ConstInt { out, value },
        Operation::EmitRestriction {
            kind: RestrictionKind::NonmanaActivationCostReduction,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticCostModifierError);
    };
    if inputs.as_slice() != [*out] {
        return Err(StaticCostModifierError);
    }
    Ok(StaticCostModifier::ControllerNonmanaActivationReduction {
        generic: positive_u32(*value)?,
    })
}

fn decode_morph_cost_increase(
    program: &Program,
) -> Result<StaticCostModifier, StaticCostModifierError> {
    let [
        Operation::ConstInt {
            out: amount_register,
            value: amount,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticCostModifierError);
    };
    if *kind != RestrictionKind::MorphCostIncrease || inputs.as_slice() != [*amount_register] {
        return Err(StaticCostModifierError);
    }
    Ok(StaticCostModifier::MorphCostIncrease {
        generic: positive_u32(*amount)?,
    })
}

fn decode_spell(program: &Program) -> Result<StaticCostModifier, StaticCostModifierError> {
    if matches!(
        program.operations.as_slice(),
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::SpellSacrificeSwampPerBlackManaSymbol,
                inputs,
            },
            Operation::Return,
        ] if inputs.is_empty()
    ) {
        return Ok(StaticCostModifier::SpellSacrificeSwampPerBlackManaSymbol);
    }
    if let [
        Operation::ConstInt {
            out: generic_register,
            value: generic,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
        && *kind == RestrictionKind::SpellCostReduction
        && inputs.as_slice() == [*generic_register]
    {
        return Ok(StaticCostModifier::SpellReduction {
            generic: positive_u32(*generic)?,
        });
    }
    if let [
        Operation::ConstInt {
            out: generic_register,
            value: generic,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::SpellCostReductionWhenTargetingSource,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
        && inputs.as_slice() == [*generic_register]
    {
        return Ok(StaticCostModifier::SpellTargetReduction {
            generic: positive_u32(*generic)?,
        });
    }
    let [
        Operation::ConstInt {
            out: color_register,
            value: color,
        },
        Operation::ConstInt {
            out: generic_register,
            value: generic,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticCostModifierError);
    };
    if *kind != RestrictionKind::SpellCostIncrease
        || inputs.as_slice() != [*color_register, *generic_register]
    {
        return Err(StaticCostModifierError);
    }
    Ok(StaticCostModifier::Spell {
        color: color_from_bit(*color)?,
        generic: positive_u32(*generic)?,
    })
}

fn decode_colored_spell(program: &Program) -> Result<StaticCostModifier, StaticCostModifierError> {
    let [
        Operation::ConstInt {
            out: spell_color_register,
            value: spell_color,
        },
        Operation::ConstInt {
            out: mana_color_register,
            value: mana_color,
        },
        Operation::ConstInt {
            out: amount_register,
            value: amount,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticCostModifierError);
    };
    if *kind != RestrictionKind::SpellColoredCostIncrease
        || inputs.as_slice()
            != [
                *spell_color_register,
                *mana_color_register,
                *amount_register,
            ]
    {
        return Err(StaticCostModifierError);
    }
    Ok(StaticCostModifier::SpellColored {
        spell_color: color_from_bit(*spell_color)?,
        color: color_from_bit(*mana_color)?,
        amount: positive_u32(*amount)?,
    })
}

fn decode_activated_ability(
    program: &Program,
) -> Result<StaticCostModifier, StaticCostModifierError> {
    if matches!(
        program.operations.as_slice(),
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::ActivatedAbilitySacrificeSwampPerBlackManaSymbol,
                inputs,
            },
            Operation::Return,
        ] if inputs.is_empty()
    ) {
        return Ok(StaticCostModifier::ActivatedAbilitySacrificeSwampPerBlackManaSymbol);
    }
    decode_legacy_activated_ability(program).or_else(|_| decode_composed_activated_ability(program))
}

fn decode_legacy_activated_ability(
    program: &Program,
) -> Result<StaticCostModifier, StaticCostModifierError> {
    let [
        Operation::ConstInt {
            out: color_register,
            value: color,
        },
        Operation::ConstInt {
            out: type_register,
            value: permanent_type,
        },
        Operation::ConstInt {
            out: generic_register,
            value: generic,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticCostModifierError);
    };
    if *kind != RestrictionKind::ActivatedAbilityCostIncrease
        || inputs.as_slice() != [*color_register, *type_register, *generic_register]
    {
        return Err(StaticCostModifierError);
    }
    Ok(StaticCostModifier::ActivatedAbility {
        selector: StaticActivatedAbilitySelector {
            color: Some(color_from_bit(*color)?),
            permanent_type: permanent_type_from_bit(*permanent_type)?,
            object_relation: StaticObjectRelation::Any,
            target_relation: StaticActivatedAbilityTargetRelation::Any,
            ability_filter: StaticActivatedAbilityFilter::Any,
        },
        modification: StaticGenericCostModification::Increase(positive_u32(*generic)?),
    })
}

fn decode_composed_activated_ability(
    program: &Program,
) -> Result<StaticCostModifier, StaticCostModifierError> {
    let [
        values @ ..,
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticCostModifierError);
    };
    let target_index = match (values.len(), kind) {
        (6, RestrictionKind::ActivatedAbilityCostModification) => None,
        (8, RestrictionKind::TargetedActivatedAbilityCostModification) => Some(3),
        _ => return Err(StaticCostModifierError),
    };
    let mut registers = Vec::with_capacity(values.len());
    let mut constants = Vec::with_capacity(values.len());
    for operation in values {
        let Operation::ConstInt { out, value } = operation else {
            return Err(StaticCostModifierError);
        };
        registers.push(*out);
        constants.push(*value);
    }
    if inputs != &registers {
        return Err(StaticCostModifierError);
    }
    let color = constants[0];
    let permanent_type = constants[1];
    let relation = constants[2];
    let target_relation = target_index.map_or(0, |index| constants[index]);
    let ability_filter = target_index.map_or(0, |index| constants[index + 1]);
    let operation = constants[values.len() - 3];
    let amount = constants[values.len() - 2];
    let minimum = constants[values.len() - 1];
    let color = if color == -1 {
        None
    } else {
        Some(color_from_bit(color)?)
    };
    let object_relation = match relation {
        1 => StaticObjectRelation::Any,
        4 => StaticObjectRelation::AttachedToSource,
        _ => return Err(StaticCostModifierError),
    };
    let target_relation = match target_relation {
        0 => StaticActivatedAbilityTargetRelation::Any,
        1 => StaticActivatedAbilityTargetRelation::TargetsSource,
        _ => return Err(StaticCostModifierError),
    };
    let ability_filter = match ability_filter {
        0 => StaticActivatedAbilityFilter::Any,
        1 => StaticActivatedAbilityFilter::Equip,
        _ => return Err(StaticCostModifierError),
    };
    let amount = positive_u32(amount)?;
    let minimum = u32::try_from(minimum).map_err(|_| StaticCostModifierError)?;
    let modification = match (operation, minimum) {
        (1, 0) => StaticGenericCostModification::Increase(amount),
        (2, minimum_total_mana) => StaticGenericCostModification::Reduce {
            amount,
            minimum_total_mana,
        },
        _ => return Err(StaticCostModifierError),
    };
    Ok(StaticCostModifier::ActivatedAbility {
        selector: StaticActivatedAbilitySelector {
            color,
            permanent_type: permanent_type_from_bit(permanent_type)?,
            object_relation,
            target_relation,
            ability_filter,
        },
        modification,
    })
}

fn color_from_bit(value: i64) -> Result<ManaColor, StaticCostModifierError> {
    [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ]
    .into_iter()
    .find(|color| i64::from(color.runtime_bit()) == value)
    .ok_or(StaticCostModifierError)
}

fn permanent_type_from_bit(value: i64) -> Result<PermanentType, StaticCostModifierError> {
    PermanentType::ALL
        .into_iter()
        .find(|permanent_type| i64::from(permanent_type.runtime_bit()) == value)
        .ok_or(StaticCostModifierError)
}

fn positive_u32(value: i64) -> Result<u32, StaticCostModifierError> {
    u32::try_from(value)
        .ok()
        .filter(|value| *value > 0)
        .ok_or(StaticCostModifierError)
}
