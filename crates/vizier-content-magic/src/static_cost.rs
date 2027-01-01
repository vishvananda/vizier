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
                | StaticObjectRelation::Token
                | StaticObjectRelation::OtherTokenThanSource
                | StaticObjectRelation::Nontoken
                | StaticObjectRelation::OtherNontokenThanSource
                | StaticObjectRelation::CardsInSourceControllerGraveyard
                | StaticObjectRelation::ChosenCreatureType
                | StaticObjectRelation::ChosenColor
                | StaticObjectRelation::PairedWithSource
                | StaticObjectRelation::ChosenObject
                | StaticObjectRelation::EnchantedByAnyAura
                | StaticObjectRelation::EquippedByAnyEquipment
                | StaticObjectRelation::SpellsCastBySourceController(_)
                | StaticObjectRelation::InZones(_) => 0,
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
    /// Loyalty counters that the cost of a loyalty ability adds (rules
    /// 606.4 and 601.2f). They are no mana.
    LoyaltyCounters(u32),
}

impl StaticGenericCostModification {
    #[must_use]
    pub fn runtime_operands(self) -> [i64; 3] {
        match self {
            Self::Increase(amount) => [1, i64::from(amount), 0],
            Self::IncreaseColored { .. } => {
                unreachable!("colored spell cost modification is not an activated modifier")
            }
            Self::LoyaltyCounters(_) => {
                unreachable!("a loyalty increase has its own marker")
            }
            Self::Reduce {
                amount,
                minimum_total_mana,
            } => [2, i64::from(amount), i64::from(minimum_total_mana)],
        }
    }
}

/// Colored mana that a reduction removes from a cost (rules 118.7b and
/// 118.7c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColoredCostReduction {
    /// Units of white, blue, black, red and green mana, in that order.
    pub units: [u8; 5],
    /// Whether a unit that the cost cannot take reduces generic mana. A rule
    /// that says it reduces only colored mana does not.
    pub spills_into_generic: bool,
}

impl ColoredCostReduction {
    #[must_use]
    pub fn total(self) -> u32 {
        self.units.into_iter().map(u32::from).sum()
    }

    /// The color of each place in `units`.
    pub const COLORS: [ManaColor; 5] = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ];
}

pub use vizier_rules::SpellCostPayer;

/// What a qualifying target of a self cost reduction is (rule 601.2c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostTargetRole {
    Permanent,
    Spell,
    /// A card in a graveyard.
    Card,
    /// A spell or ability on the stack.
    StackObject,
}

impl CostTargetRole {
    /// The second operand of the restriction. A permanent has none.
    #[must_use]
    pub const fn operand(self) -> Option<i64> {
        match self {
            Self::Permanent => None,
            Self::Spell => Some(1),
            Self::Card => Some(2),
            Self::StackObject => Some(3),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticCostModifier<'a> {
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
    /// A zero mask selects all spells. Exclusion negates the entire union.
    FilteredSpellIncrease {
        payer: SpellCostPayer,
        card_types: u8,
        exclude: bool,
        generic: u32,
    },
    /// CR 601.2f. Alternatives within one dimension count once. A zero card
    /// type mask accepts every type. An empty color set requires colorless.
    FilteredSpellReduction {
        card_types: u8,
        colors: Option<crate::ColorSet>,
        generic: u32,
    },
    /// CR 601.2f. The alternatives are one filter on the spell being cast.
    SpellSubtypeReduction {
        first: &'a str,
        second: Option<&'a str>,
        generic: u32,
    },
    SpellChosenCardTypeReduction {
        generic: u32,
    },
    /// CR 601.2f. Reduce generic mana for each color in the intersection
    /// of the spell's colors and the source's linked entry choice.
    SpellChosenColorReduction {
        generic: u32,
    },
    /// Generic reduction per card in the caster's graveyard sharing a name
    /// with the spell being cast (CR 601.2f).
    SpellGraveyardNameReduction {
        generic: u32,
    },
    /// CR 601.2f. One predicate over the spell being cast, for any printed
    /// filter without an older form. No predicate accepts every spell.
    FilteredSpellAdjustment {
        payer: SpellCostPayer,
        predicate: Option<&'a vizier_rules::ObjectPredicate>,
        words: crate::SpellFilterWords<'a>,
        /// The inputs after the words, which are the program's parameters:
        /// the source of the rule and its controller, as the filter reads
        /// them.
        bound: &'a [vizier_rules::Register],
        generic: u32,
        /// The colored mana that the reduction removes as well.
        colored: Option<ColoredCostReduction>,
        increase: bool,
        /// The register of the ability's condition program that counts how
        /// often the adjustment applies (rule 601.2f).
        count: Option<u16>,
        /// The life that the caster may pay to take the colored unit (rule
        /// 601.2b). `None` is a change that applies with no choice.
        life: Option<u32>,
    },
    /// CR 602.2b and 601.2f. A change of what activating an ability costs.
    /// `payer` is who activates, and the predicate reads the object whose
    /// ability it is. No predicate accepts every ability, in every zone.
    ActivationAdjustment {
        payer: SpellCostPayer,
        predicate: Option<&'a vizier_rules::ObjectPredicate>,
        words: crate::SpellFilterWords<'a>,
        /// The inputs after the words: the source of the rule and its
        /// controller, as the filter reads them.
        bound: &'a [vizier_rules::Register],
        control: crate::ActivationSourceControl,
        class: crate::ActivationClass,
        /// Register of the condition program holding the multiplier, if any.
        count: Option<u16>,
        modification: StaticGenericCostModification,
    },
    SelfSpellReductionIfControlsSubtype {
        subtype: &'a str,
        generic: u32,
    },
    SelfSpellReductionIfOpponentCounters {
        generic: u32,
        condition: crate::OpponentCounterThreshold,
    },
    /// CR 601.2f. `generic` for each one that the ability's condition program
    /// counts into `register`.
    SelfSpellReductionByCount {
        generic: u32,
        register: u16,
        /// The colored mana that each one removes as well.
        colored: Option<ColoredCostReduction>,
        /// The reduction is for a flashback cast only (rule 702.34a).
        flashback: bool,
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
    /// CR 601.2f. The ability's condition program accepts the caster.
    SelfSpellReductionIfCondition {
        generic: u32,
        /// The colored mana that the reduction removes as well.
        colored: Option<ColoredCostReduction>,
    },
    /// CR 601.2f. The ability's condition program accepts an announced target.
    SelfSpellReductionIfTargetMatches {
        generic: u32,
        colored: Option<ColoredCostReduction>,
        target: CostTargetRole,
    },
    /// CR 601.2f. The increase of a spell by the same test of a target.
    SelfSpellIncreaseIfTargetMatches {
        generic: u32,
        target: CostTargetRole,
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
    /// A commander that the controller of the rule designated costs {1} less
    /// for each time it was cast from the command zone this game, by any
    /// caster (CR 601.2f, 903.8).
    CommanderSpellReductionPerCast,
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
) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
    if program.kind != ProgramKind::ContinuousContribution || !program.captures.is_empty() {
        return Err(StaticCostModifierError);
    }
    // Only a filtered adjustment binds its source, to read its choice.
    if !program.parameters.is_empty() {
        return crate::static_cost_filtered::decode(program);
    }
    crate::static_cost_bargain::decode(program)
        .or_else(|_| crate::static_cost_raid::decode(program))
        .or_else(|_| crate::static_cost_tapped_target::decode(program))
        .or_else(|_| crate::static_cost_condition::decode(program))
        .or_else(|_| crate::static_cost_counted::decode(program))
        .or_else(|_| crate::static_cost_chosen_card_type::decode(program))
        .or_else(|_| crate::static_cost_graveyard_name::decode(program))
        .or_else(|_| crate::static_cost_filtered::decode(program))
        .or_else(|_| decode_filtered_spell(program))
        .or_else(|_| decode_subtype_spell(program))
        .or_else(|_| crate::static_cost_opponent_counters::decode(program))
        .or_else(|_| crate::static_cost_instant_sorcery::decode(program))
        .or_else(|_| decode_spell(program))
        .or_else(|_| decode_morph_cost_increase(program))
        .or_else(|_| decode_activated_ability(program))
        .or_else(|_| decode_nonmana_activation_reduction(program))
}

fn decode_nonmana_activation_reduction(
    program: &Program,
) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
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
) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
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

fn decode_spell(program: &Program) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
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
    if matches!(
        program.operations.as_slice(),
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::CommanderSpellCostReductionPerCast,
                inputs,
            },
            Operation::Return,
        ] if inputs.is_empty()
    ) {
        return Ok(StaticCostModifier::CommanderSpellReductionPerCast);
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

fn decode_subtype_spell(
    program: &Program,
) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
    use vizier_rules::ValueType;
    let [
        terms @ ..,
        Operation::ConstInt { out: amount, value },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticCostModifierError);
    };
    let (first, second) = match (kind, terms) {
        (
            RestrictionKind::SpellCostReductionForSubtype
            | RestrictionKind::SelfSpellCostReductionIfControlsSubtype,
            [Operation::ConstSubtype { out, value: name }],
        ) if out.value_type == ValueType::Subtype && inputs.as_slice() == [*out, *amount] => {
            (name.as_str(), None)
        }
        (
            RestrictionKind::SpellCostReductionForEitherSubtype,
            [
                Operation::ConstSubtype {
                    out: a,
                    value: first,
                },
                Operation::ConstSubtype {
                    out: b,
                    value: second,
                },
            ],
        ) if a.value_type == ValueType::Subtype
            && b.value_type == ValueType::Subtype
            && a != b
            && first != second
            && inputs.as_slice() == [*a, *b, *amount] =>
        {
            (first.as_str(), Some(second.as_str()))
        }
        _ => return Err(StaticCostModifierError),
    };
    if amount.value_type != ValueType::Int
        || std::iter::once(first)
            .chain(second)
            .any(|name| name.is_empty() || crate::is_land_subtype(name))
    {
        return Err(StaticCostModifierError);
    }
    if *kind == RestrictionKind::SelfSpellCostReductionIfControlsSubtype {
        return Ok(StaticCostModifier::SelfSpellReductionIfControlsSubtype {
            subtype: first,
            generic: positive_u32(*value)?,
        });
    }
    Ok(StaticCostModifier::SpellSubtypeReduction {
        first,
        second,
        generic: positive_u32(*value)?,
    })
}

fn decode_filtered_spell(
    program: &Program,
) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
    let [
        Operation::ConstInt {
            out: first,
            value: a,
        },
        Operation::ConstInt {
            out: second,
            value: b,
        },
        Operation::ConstInt {
            out: third,
            value: amount,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticCostModifierError);
    };
    if inputs.as_slice() != [*first, *second, *third] {
        return Err(StaticCostModifierError);
    }
    let amount = positive_u32(*amount)?;
    match kind {
        RestrictionKind::SpellColoredCostIncrease => Ok(StaticCostModifier::SpellColored {
            spell_color: color_from_bit(*a)?,
            color: color_from_bit(*b)?,
            amount,
        }),
        RestrictionKind::SpellCostIncreaseForTypes => {
            let payer = match *a {
                0 => SpellCostPayer::Any,
                1 => SpellCostPayer::SourceController,
                2 => SpellCostPayer::Opponent,
                3 => SpellCostPayer::Nonactive,
                4 => SpellCostPayer::SourceAttachedPlayer,
                _ => return Err(StaticCostModifierError),
            };
            let card_types = u8::try_from(b.unsigned_abs()).map_err(|_| StaticCostModifierError)?;
            Ok(StaticCostModifier::FilteredSpellIncrease {
                payer,
                card_types,
                exclude: *b < 0,
                generic: amount,
            })
        }
        RestrictionKind::SpellCostReductionForCharacteristics => {
            let card_types = u8::try_from(*a).map_err(|_| StaticCostModifierError)?;
            let colors = match *b {
                -1 if card_types != 0 => None,
                bits => Some(
                    crate::ColorSet::from_bits(
                        u8::try_from(bits).map_err(|_| StaticCostModifierError)?,
                    )
                    .map_err(|_| StaticCostModifierError)?,
                ),
            };
            Ok(StaticCostModifier::FilteredSpellReduction {
                card_types,
                colors,
                generic: amount,
            })
        }
        _ => Err(StaticCostModifierError),
    }
}

fn decode_activated_ability(
    program: &Program,
) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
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
) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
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
) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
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
