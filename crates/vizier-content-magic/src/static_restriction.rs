#[path = "static_restriction_bounded_spell.rs"]
mod bounded_spell;
use std::fmt;

use vizier_rules::{Operation, Program, ProgramKind, RestrictionKind};

use crate::{
    BasicLandType, GrantedKeyword, ManaColor, PermanentType, SourceTapCondition,
    UntapRestrictionSubject,
};

#[path = "static_restriction_attack_history.rs"]
mod attack_history;
#[path = "static_restriction_blocker_power.rs"]
mod blocker_power;
#[path = "static_restriction_damage_operands.rs"]
mod damage_operands;
#[path = "static_restriction_damage_validation.rs"]
mod damage_validation;
pub use damage_operands::{PERMANENT_DAMAGE_SOURCE_BIT, UNBLOCKED_CREATURE_DAMAGE_SOURCE};
use damage_operands::{
    decode_damage_condition, decode_damage_outcome, decode_damage_recipient, qualify_damage_source,
};
#[cfg(test)]
pub(crate) use damage_validation::attached_redirection_requires_an_unfiltered_controller_damage_replacement;
#[path = "static_restriction_life_gain.rs"]
mod life_gain;
#[cfg(test)]
pub(crate) use blocker_power::tests::blocker_power_decode_requires_the_bound_threshold_operand;

pub const CHOSEN_COLOR_DAMAGE_SOURCE_RUNTIME_VALUE: i64 = -1;
pub const LAST_CHOSEN_COLOR_DAMAGE_SOURCE_RUNTIME_VALUE: i64 = -2;

/// The landwalk restriction's reserved operand for "no land type at all".
///
/// The central rules IR keeps one landwalk restriction kind, and its typed
/// operand must be a nonempty identifier, so a global landwalk exception is
/// spelled as a landwalk restriction over this marker. It is not a printable
/// subtype and never reaches the subtype registry; a named subtype still
/// decodes as an ordinary landwalk grant.
pub const NO_LANDWALK_SUBTYPE: &str = "!no-land-type";

/// The property of a defending player's land that enables a landwalk ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandwalkLandQuality {
    Legendary,
    Nonbasic,
    Snow,
}

impl LandwalkLandQuality {
    pub const ALL: [Self; 3] = [Self::Legendary, Self::Nonbasic, Self::Snow];

    #[must_use]
    pub const fn restriction_kind(self) -> RestrictionKind {
        match self {
            Self::Legendary => RestrictionKind::LegendaryLandwalk,
            Self::Nonbasic => RestrictionKind::NonbasicLandwalk,
            Self::Snow => RestrictionKind::SnowLandwalk,
        }
    }

    #[must_use]
    pub const fn from_restriction_kind(kind: RestrictionKind) -> Option<Self> {
        match kind {
            RestrictionKind::LegendaryLandwalk => Some(Self::Legendary),
            RestrictionKind::NonbasicLandwalk => Some(Self::Nonbasic),
            RestrictionKind::SnowLandwalk => Some(Self::Snow),
            _ => None,
        }
    }

    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::Legendary => 1,
            Self::Nonbasic => 2,
            Self::Snow => 3,
        }
    }

    #[must_use]
    pub const fn oracle_name(self) -> &'static str {
        match self {
            Self::Legendary => "Legendary landwalk",
            Self::Nonbasic => "Nonbasic landwalk",
            Self::Snow => "Snow landwalk",
        }
    }
}
/// Marks the damage-source operand as "sources of the chosen color" instead of
/// a permanent-type bitmask. The bitmask is never negative, so the two domains
/// stay disjoint and existing encodings keep their meaning.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticPlayerReference {
    SourceController,
    ChosenPlayer,
}

impl StaticPlayerReference {
    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::SourceController => 1,
            Self::ChosenPlayer => 2,
        }
    }

    const fn from_runtime_tag(value: i64) -> Option<Self> {
        match value {
            1 => Some(Self::SourceController),
            2 => Some(Self::ChosenPlayer),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaximumHandSize {
    Unlimited,
    Fixed(u16),
}

impl MaximumHandSize {
    pub const UNLIMITED_RUNTIME_VALUE: i64 = -1;

    #[must_use]
    pub fn runtime_value(self) -> i64 {
        match self {
            Self::Unlimited => Self::UNLIMITED_RUNTIME_VALUE,
            Self::Fixed(value) => i64::from(value),
        }
    }

    fn from_runtime_value(value: i64) -> Option<Self> {
        if value == Self::UNLIMITED_RUNTIME_VALUE {
            return Some(Self::Unlimited);
        }
        u16::try_from(value).ok().map(Self::Fixed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaticDamageSource {
    Any,
    ChosenColor,
    LastChosenColor,
    AttachedObject,
    PermanentTypes(Vec<PermanentType>),
    CardTypes(Vec<StaticDamageCardType>),
    Subtype(String),
    BattlefieldTypes(Vec<PermanentType>),
    BattlefieldSubtype(String),
    UnblockedCreature,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticDamageCardType {
    Instant,
    Sorcery,
}

impl StaticDamageCardType {
    #[must_use]
    pub const fn oracle_name(self) -> &'static str {
        match self {
            Self::Instant => "Instant",
            Self::Sorcery => "Sorcery",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticDamageRecipient {
    Source,
    AttachedObject,
    SourceAndCreaturesBandedWithSource,
    ControllerCreatures,
    AttachedObjectAndSource,
    Controller,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StaticTargetingOrigin {
    Spell,
    Ability,
    SpellOrAbility,
}

impl StaticTargetingOrigin {
    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::Spell => 1,
            Self::Ability => 2,
            Self::SpellOrAbility => 3,
        }
    }

    pub(crate) const fn from_runtime_tag(value: i64) -> Option<Self> {
        match value {
            1 => Some(Self::Spell),
            2 => Some(Self::Ability),
            3 => Some(Self::SpellOrAbility),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticDamageCondition {
    Always,
    SourceAttacking,
    SourceUntapped,
    CombatOnly,
    AttachedObjectNotEnchantment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticDamageOutcome {
    Prevent,
    RedirectToSource,
    RedirectToAttachedObject,
    RedirectToAttachedObjectController,
    ControllerLifeFloor {
        minimum: i64,
    },
    /// Sources of these colors deal damage as colorless sources. Decoded from
    /// its own restriction kind, never from a damage-interception program.
    ColorlessSourceForColors {
        mask: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaticRestriction {
    Dredge {
        count: u32,
    },
    AdditionalBlockCapacity {
        additional: u16,
    },
    CanBlockAnyNumber,
    CantAttackUnlessDefenderControlsBasicLand {
        land_type: BasicLandType,
    },
    CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast {
        minimum_power: i64,
    },
    CantAttack,
    CantActivateAbilities,
    AttacksEachCombatIfAble,
    AssignCombatDamageUsingToughness,
    CantBeBlocked,
    CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent,
    MayAssignCombatDamageAsUnblocked,
    CantBeBlockedByLowerPower,
    CantBeBlockedExceptByThreeOrMore,
    CantBeBlockedByMoreThanOne,
    CantBeBlockedByWalls,
    BlockableOnlyByWallsOrFlying,
    ProtectionFromArtifacts,
    ProtectionFromInstants,
    CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand {
        minimum_power: i64,
    },
    CantBlock,
    CanBlockOnlyFlying,
    CantBlockAttackerPowerAtLeast {
        minimum_power: i64,
    },
    CantBlockAttackerColorPowerAtLeast {
        color: ManaColor,
        minimum_power: i64,
    },
    CantBlockAttackerPowerAtLeastUnlessPaid {
        minimum_power: i64,
        generic_cost: u32,
    },
    CantAttackUnlessOtherCreaturesAttack {
        minimum: u16,
    },
    CantBlockUnlessOtherCreaturesBlock {
        minimum: u16,
    },
    DoesNotUntapDuringControllersUntapStep {
        subject: UntapRestrictionSubject,
    },
    MayChooseNotToUntapSource,
    UntapMaximum {
        permanent_type: PermanentType,
        maximum: u16,
        source_tap_condition: SourceTapCondition,
    },
    PlayersSkipUntapSteps,
    OptionalSkipTurnWhileTapped,
    OptionalSkipDrawDuringDrawStep,
    SkipDrawDuringDrawStep,
    IncreaseLifeGain {
        amount: i64,
    },
    OptionalSkipDrawStepGainLife {
        life: i64,
    },
    PlayWithHandRevealed,
    ReplaceDrawWithRevealTopCreature,
    MaximumHandSize {
        player: StaticPlayerReference,
        maximum: MaximumHandSize,
    },
    EffectDiscardMayTopdeck,
    ControllerHasHexproof,
    CantLoseForLifeTotal,
    PlayersCantGainLife,
    ReplaceLifeGainWithDraw,
    RedirectUnblockedCombatDamageToSource,
    DamageInterception {
        source: StaticDamageSource,
        recipient: StaticDamageRecipient,
        condition: StaticDamageCondition,
        outcome: StaticDamageOutcome,
    },
    CantBeBlockedByPermanentTypes {
        permanent_types: Vec<PermanentType>,
    },
    CantBeBlockedByBlockerPowerAtLeast {
        minimum_power: i64,
    },
    CantBeBlockedByBlockerPowerAtMost {
        maximum_power: i64,
    },
    CantBeBlockedByColors {
        colors: Vec<ManaColor>,
    },
    CantBeBlockedByKeyword {
        keyword: GrantedKeyword,
    },
    LandwalkSubtype {
        subtype: String,
    },
    LandwalkLandQuality(LandwalkLandQuality),
    SnowLandwalkSubtype {
        subtype: String,
    },
    AuraSacrificeForIndestructible,
    EnchantedCreatureWouldDieReturnToHand,
    LandwalkDoesNotApply,
    CantCastSpellsOrPlayLandsFromOriginalExpansion {
        expansion: crate::ExpansionCode,
    },
    PlayersCantPlayLands,
    LandsCantEnterBattlefield,
    SplitSecond,
    FlashWithCleanupSacrifice,
    ExileSourceInsteadOfGraveyard,
    ExileInstantOrSorceryCardsInsteadOfGraveyard,
    SpellCantBeCountered,
    ControllerCreatureSpellsCantBeCountered,
    DoubleDamageFromControlledOddManaSources,
    OpponentsCantCastSpellsDuringControllersTurn,
    OpponentsCantCastSpellsWithManaValueAtMost {
        maximum: u32,
    },
    OpponentsPermanentTypesEnterTapped {
        permanent_types: Vec<PermanentType>,
    },
    PermanentsEnterTapped,
    PermanentTypesEnterTapped {
        permanent_types: Vec<PermanentType>,
    },
    PlayersHandsRevealed,
    RevealedDrawDeniableForLife {
        life: i64,
    },
    DamageSourceColorOverride {
        colors: Vec<ManaColor>,
    },
    OpponentsMustChooseFlagbearer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticRestrictionError;

impl fmt::Display for StaticRestrictionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid static restriction program")
    }
}

impl std::error::Error for StaticRestrictionError {}

/// Decodes the bounded execution plan for a verified static restriction.
///
/// # Errors
///
/// Returns an error unless the program has the canonical typed shape for a
/// supported static restriction.
pub fn decode_static_restriction(
    program: &Program,
) -> Result<StaticRestriction, StaticRestrictionError> {
    if let Some(branch) = crate::source_count_condition::decode_source_count_branch(program) {
        if program.kind != ProgramKind::ContinuousContribution
            || program.parameters.as_slice() != [branch.source]
            || !branch.prefix.is_empty()
            || !branch.else_operations.is_empty()
            || !program.captures.is_empty()
        {
            return Err(StaticRestrictionError);
        }
        let [
            Operation::EmitRestriction {
                kind: RestrictionKind::SpellCantBeCountered,
                inputs,
            },
        ] = branch.then_operations
        else {
            return Err(StaticRestrictionError);
        };
        if !inputs.is_empty() {
            return Err(StaticRestrictionError);
        }
        return Ok(StaticRestriction::SpellCantBeCountered);
    }
    if let Some(count) = crate::dredge::decode(program) {
        return Ok(StaticRestriction::Dredge { count });
    }
    if let Some(restriction) = decode_counter_conditioned_source_untap(program)? {
        return Ok(restriction);
    }
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || !program.required_capabilities.is_empty()
    {
        return Err(StaticRestrictionError);
    }
    if let Some(restriction) = decode_mandatory_draw_skip(&program.operations) {
        return Ok(restriction);
    }
    if let Some(restriction) = decode_empty_restriction(&program.operations) {
        return Ok(restriction);
    }
    if let Some(restriction) = decode_damage_or_evasion_restriction(&program.operations)? {
        return Ok(restriction);
    }
    if let Some(restriction) = decode_blocker_keyword_restriction(&program.operations)? {
        return Ok(restriction);
    }
    if let Some(restriction) = decode_scalar_static_restriction(&program.operations)? {
        return Ok(restriction);
    }
    if let Some(restriction) = decode_card_type_damage_restriction(&program.operations)? {
        return Ok(restriction);
    }
    if let Some(restriction) = decode_filtered_untap_restriction(&program.operations)? {
        return Ok(restriction);
    }
    decode_direct_restriction(&program.operations)
}

fn decode_direct_restriction(
    operations: &[Operation],
) -> Result<StaticRestriction, StaticRestrictionError> {
    if let Some(restriction) = life_gain::decode(operations) {
        return restriction;
    }
    if let Some(restriction) = bounded_spell::decode(operations) {
        return restriction;
    }
    if let Some(restriction) = attack_history::decode(operations) {
        return restriction;
    }
    if let Some(restriction) = blocker_power::decode(operations) {
        return Ok(restriction);
    }
    if let Some(restriction) = decode_snow_power_restriction(operations) {
        return Ok(restriction);
    }
    if let Some(restriction) = decode_block_capacity_restriction(operations)? {
        return Ok(restriction);
    }
    match operations {
        [
            Operation::ConstInt {
                out: minimum_register,
                value: minimum_power,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast
            && inputs.as_slice() == [*minimum_register] =>
        {
            Ok(
                StaticRestriction::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast {
                    minimum_power: *minimum_power,
                },
            )
        }
        [
            Operation::ConstInt {
                out: minimum_register,
                value: minimum_power,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::CantBlockAttackerPowerAtLeast
            && inputs.as_slice() == [*minimum_register] =>
        {
            if *minimum_power == i64::MIN {
                return Ok(StaticRestriction::CantBlock);
            }
            Ok(StaticRestriction::CantBlockAttackerPowerAtLeast {
                minimum_power: *minimum_power,
            })
        }
        [
            Operation::ConstInt {
                out: minimum_register,
                value: minimum_power,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::CantBeBlockedByBlockerPowerAtLeast
            && inputs.as_slice() == [*minimum_register] =>
        {
            Ok(StaticRestriction::CantBeBlockedByBlockerPowerAtLeast {
                minimum_power: *minimum_power,
            })
        }
        [
            Operation::ConstInt {
                out: minimum_register,
                value: minimum_power,
            },
            Operation::ConstInt {
                out: color_register,
                value: color,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::CantBlockAttackerColorPowerAtLeast
            && inputs.as_slice() == [*minimum_register, *color_register] =>
        {
            Ok(StaticRestriction::CantBlockAttackerColorPowerAtLeast {
                color: decode_mana_color(*color)?,
                minimum_power: *minimum_power,
            })
        }
        [
            Operation::ConstInt {
                out: minimum_register,
                value: minimum_power,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::DoesNotUntapCreaturePowerAtLeast
            && inputs.as_slice() == [*minimum_register] =>
        {
            Ok(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::CreaturePowerAtLeast {
                    minimum_power: *minimum_power,
                },
            })
        }
        [
            Operation::ConstInt {
                out: counter_register,
                value: counter,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::ReplaceUntapWithCounterRemoval
            && inputs.as_slice() == [*counter_register] =>
        {
            Ok(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::PermanentsWithCounter {
                    counter: crate::CounterKind::from_runtime_tag(*counter)
                        .ok_or(StaticRestrictionError)?,
                },
            })
        }
        [
            Operation::ConstInt {
                out: permanent_type_register,
                value: permanent_type,
            },
            Operation::ConstInt {
                out: color_register,
                value: color,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::DoesNotUntapPermanentTypeAndColor
            && inputs.as_slice() == [*permanent_type_register, *color_register] =>
        {
            Ok(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::PermanentTypeAndColor {
                    permanent_type: decode_permanent_type(*permanent_type)?,
                    color: decode_mana_color(*color)?,
                },
            })
        }
        [
            Operation::ConstInt {
                out: permanent_type_register,
                value: permanent_type,
            },
            Operation::ConstInt {
                out: maximum_register,
                value: maximum,
            },
            Operation::ConstInt {
                out: source_condition_register,
                value: source_condition,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::UntapMaximum
            && inputs.as_slice()
                == [
                    *permanent_type_register,
                    *maximum_register,
                    *source_condition_register,
                ] =>
        {
            let permanent_type = decode_permanent_type(*permanent_type)?;
            let maximum = u16::try_from(*maximum)
                .ok()
                .filter(|maximum| *maximum == 1)
                .ok_or(StaticRestrictionError)?;
            Ok(StaticRestriction::UntapMaximum {
                permanent_type,
                maximum,
                source_tap_condition: source_tap_condition(*source_condition)?,
            })
        }
        _ => Err(StaticRestrictionError),
    }
}

fn decode_block_capacity_restriction(
    operations: &[Operation],
) -> Result<Option<StaticRestriction>, StaticRestrictionError> {
    match operations {
        [
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::CanBlockAnyNumber && inputs.is_empty() => {
            Ok(Some(StaticRestriction::CanBlockAnyNumber))
        }
        [
            Operation::ConstInt {
                out: minimum_register,
                value: minimum,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::CantAttackUnlessOtherCreaturesAttack
            && inputs.as_slice() == [*minimum_register] =>
        {
            Ok(Some(
                StaticRestriction::CantAttackUnlessOtherCreaturesAttack {
                    minimum: u16::try_from(*minimum)
                        .ok()
                        .filter(|minimum| *minimum > 0)
                        .ok_or(StaticRestrictionError)?,
                },
            ))
        }
        [
            Operation::ConstInt {
                out: minimum_register,
                value: minimum,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::CantBlockUnlessOtherCreaturesBlock
            && inputs.as_slice() == [*minimum_register] =>
        {
            Ok(Some(
                StaticRestriction::CantBlockUnlessOtherCreaturesBlock {
                    minimum: u16::try_from(*minimum)
                        .ok()
                        .filter(|minimum| *minimum > 0)
                        .ok_or(StaticRestrictionError)?,
                },
            ))
        }
        _ => Ok(None),
    }
}

fn decode_snow_power_restriction(operations: &[Operation]) -> Option<StaticRestriction> {
    let [
        Operation::ConstInt {
            out: minimum_register,
            value: minimum_power,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    (*kind == RestrictionKind::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand
        && inputs.as_slice() == [*minimum_register])
    .then_some(
        StaticRestriction::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand {
            minimum_power: *minimum_power,
        },
    )
}

fn decode_blocker_keyword_restriction(
    operations: &[Operation],
) -> Result<Option<StaticRestriction>, StaticRestrictionError> {
    let [
        Operation::ConstInt {
            out: keyword_register,
            value: keyword,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = operations
    else {
        return Ok(None);
    };
    if *kind != RestrictionKind::CantBeBlockedByKeyword || inputs.as_slice() != [*keyword_register]
    {
        return Ok(None);
    }
    let keyword = GrantedKeyword::from_runtime_tag(*keyword).ok_or(StaticRestrictionError)?;
    Ok(Some(StaticRestriction::CantBeBlockedByKeyword { keyword }))
}

fn decode_scalar_static_restriction(
    operations: &[Operation],
) -> Result<Option<StaticRestriction>, StaticRestrictionError> {
    match operations {
        [
            Operation::ConstInt {
                out: player_register,
                value: player,
            },
            Operation::ConstInt {
                out: maximum_register,
                value: maximum,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::MaximumHandSize
            && inputs.as_slice() == [*player_register, *maximum_register] =>
        {
            Ok(Some(StaticRestriction::MaximumHandSize {
                player: StaticPlayerReference::from_runtime_tag(*player)
                    .ok_or(StaticRestrictionError)?,
                maximum: MaximumHandSize::from_runtime_value(*maximum)
                    .ok_or(StaticRestrictionError)?,
            }))
        }
        [
            Operation::ConstInt {
                out: expansion_register,
                value: expansion,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::CantCastSpellsOrPlayLandsFromOriginalExpansion
            && inputs.as_slice() == [*expansion_register] =>
        {
            Ok(Some(
                StaticRestriction::CantCastSpellsOrPlayLandsFromOriginalExpansion {
                    expansion: crate::ExpansionCode::from_raw(
                        u64::try_from(*expansion).map_err(|_| StaticRestrictionError)?,
                    )
                    .map_err(|_| StaticRestrictionError)?,
                },
            ))
        }
        [
            Operation::ConstInt {
                out: additional_register,
                value: additional,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::AdditionalBlockCapacity
            && inputs.as_slice() == [*additional_register] =>
        {
            Ok(Some(StaticRestriction::AdditionalBlockCapacity {
                additional: u16::try_from(*additional)
                    .ok()
                    .filter(|additional| *additional > 0)
                    .ok_or(StaticRestrictionError)?,
            }))
        }
        [
            Operation::ConstInt {
                out: permanent_types_register,
                value: permanent_types,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::OpponentsPermanentTypesEnterTapped
            && inputs.as_slice() == [*permanent_types_register] =>
        {
            Ok(Some(
                StaticRestriction::OpponentsPermanentTypesEnterTapped {
                    permanent_types: decode_permanent_types(*permanent_types)?,
                },
            ))
        }
        [
            Operation::ConstInt {
                out: permanent_types_register,
                value: permanent_types,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::PermanentTypesEnterTapped
            && inputs.as_slice() == [*permanent_types_register] =>
        {
            Ok(Some(StaticRestriction::PermanentTypesEnterTapped {
                permanent_types: decode_permanent_types(*permanent_types)?,
            }))
        }
        [
            Operation::ConstInt {
                out: land_type_register,
                value: land_type,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::CantAttackUnlessDefenderControlsBasicLand
            && inputs.as_slice() == [*land_type_register] =>
        {
            Ok(Some(
                StaticRestriction::CantAttackUnlessDefenderControlsBasicLand {
                    land_type: basic_land_type(*land_type)?,
                },
            ))
        }
        [
            Operation::ConstInt {
                out: minimum_register,
                value: minimum_power,
            },
            Operation::ConstInt {
                out: generic_cost_register,
                value: generic_cost,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::CantBlockAttackerPowerAtLeastUnlessPaid
            && inputs.as_slice() == [*minimum_register, *generic_cost_register] =>
        {
            Ok(Some(
                StaticRestriction::CantBlockAttackerPowerAtLeastUnlessPaid {
                    minimum_power: *minimum_power,
                    generic_cost: u32::try_from(*generic_cost)
                        .map_err(|_| StaticRestrictionError)?,
                },
            ))
        }
        _ => Ok(None),
    }
}

fn decode_mandatory_draw_skip(operations: &[Operation]) -> Option<StaticRestriction> {
    let [
        Operation::ConstBool {
            out: marker,
            value: true,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    (*kind == RestrictionKind::OptionalSkipDrawDuringDrawStep && inputs.as_slice() == [*marker])
        .then_some(StaticRestriction::SkipDrawDuringDrawStep)
}

fn decode_filtered_untap_restriction(
    operations: &[Operation],
) -> Result<Option<StaticRestriction>, StaticRestrictionError> {
    match operations {
        [
            Operation::ConstInt {
                out: permanent_type_register,
                value: permanent_type,
            },
            Operation::ConstInt {
                out: value_register,
                value,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if matches!(
            kind,
            RestrictionKind::DoesNotUntapPermanentTypeAndBasicLandType
                | RestrictionKind::DoesNotUntapCreatureWithoutKeyword
                | RestrictionKind::DoesNotUntapPermanentTypeAndKeyword
        ) && inputs.as_slice() == [*permanent_type_register, *value_register] =>
        {
            let permanent_type = decode_permanent_type(*permanent_type)?;
            let subject = match kind {
                RestrictionKind::DoesNotUntapPermanentTypeAndBasicLandType => {
                    UntapRestrictionSubject::PermanentTypeAndBasicLandType {
                        permanent_type,
                        land_type: basic_land_type(*value)?,
                    }
                }
                RestrictionKind::DoesNotUntapCreatureWithoutKeyword
                    if permanent_type == PermanentType::Creature =>
                {
                    UntapRestrictionSubject::CreatureWithoutKeyword {
                        keyword: GrantedKeyword::from_runtime_tag(*value)
                            .ok_or(StaticRestrictionError)?,
                    }
                }
                RestrictionKind::DoesNotUntapPermanentTypeAndKeyword => {
                    UntapRestrictionSubject::PermanentTypeAndKeyword {
                        permanent_type,
                        keyword: GrantedKeyword::from_runtime_tag(*value)
                            .ok_or(StaticRestrictionError)?,
                    }
                }
                _ => return Err(StaticRestrictionError),
            };
            Ok(Some(
                StaticRestriction::DoesNotUntapDuringControllersUntapStep { subject },
            ))
        }
        _ => Ok(None),
    }
}

fn decode_damage_or_evasion_restriction(
    operations: &[Operation],
) -> Result<Option<StaticRestriction>, StaticRestrictionError> {
    let restriction = match operations {
        [
            Operation::ConstInt {
                out: colors_register,
                value: colors,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::DamageSourceColorOverride
            && inputs.as_slice() == [*colors_register] =>
        {
            StaticRestriction::DamageSourceColorOverride {
                colors: decode_mana_colors(*colors)?,
            }
        }
        [
            Operation::ConstInt {
                out: outcome_register,
                value: outcome,
            },
            Operation::ConstInt {
                out: permanent_types_register,
                value: permanent_types,
            },
            Operation::ConstInt {
                out: recipient_register,
                value: recipient,
            },
            Operation::ConstInt {
                out: condition_register,
                value: condition,
            },
            Operation::ConstInt {
                out: value_register,
                value,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::DamageInterception
            && inputs.as_slice()
                == [
                    *outcome_register,
                    *permanent_types_register,
                    *recipient_register,
                    *condition_register,
                    *value_register,
                ] =>
        {
            let source = match *permanent_types {
                CHOSEN_COLOR_DAMAGE_SOURCE_RUNTIME_VALUE => StaticDamageSource::ChosenColor,
                LAST_CHOSEN_COLOR_DAMAGE_SOURCE_RUNTIME_VALUE => {
                    StaticDamageSource::LastChosenColor
                }
                ATTACHED_OBJECT_DAMAGE_SOURCE_RUNTIME_VALUE => StaticDamageSource::AttachedObject,
                UNBLOCKED_CREATURE_DAMAGE_SOURCE => StaticDamageSource::UnblockedCreature,
                value => decode_damage_permanent_types(value)?,
            };
            let (source, condition) = qualify_damage_source(source, *condition)?;
            let recipient = decode_damage_recipient(*recipient)?;
            let outcome = decode_damage_outcome(*outcome, *value)?;
            if !damage_validation::allows(&source, recipient, condition, outcome) {
                return Err(StaticRestrictionError);
            }
            StaticRestriction::DamageInterception {
                source,
                recipient,
                condition,
                outcome,
            }
        }
        [
            Operation::ConstInt {
                out: outcome_register,
                value: outcome,
            },
            Operation::ConstSubtype {
                out: subtype_register,
                value: subtype,
            },
            Operation::ConstInt {
                out: recipient_register,
                value: recipient,
            },
            Operation::ConstInt {
                out: condition_register,
                value: condition,
            },
            Operation::ConstInt {
                out: value_register,
                value,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::SubtypeDamageInterception
            && inputs.as_slice()
                == [
                    *outcome_register,
                    *subtype_register,
                    *recipient_register,
                    *condition_register,
                    *value_register,
                ]
            && !subtype.trim().is_empty() =>
        {
            let recipient = decode_damage_recipient(*recipient)?;
            let (source, condition) =
                qualify_damage_source(StaticDamageSource::Subtype(subtype.clone()), *condition)?;
            let outcome = decode_damage_outcome(*outcome, *value)?;
            if !matches!(outcome, StaticDamageOutcome::Prevent) {
                return Err(StaticRestrictionError);
            }
            StaticRestriction::DamageInterception {
                source,
                recipient,
                condition,
                outcome,
            }
        }
        [
            Operation::ConstInt {
                out: permanent_types_register,
                value: permanent_types,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::CantBeBlockedByPermanentTypes
            && inputs.as_slice() == [*permanent_types_register] =>
        {
            StaticRestriction::CantBeBlockedByPermanentTypes {
                permanent_types: decode_permanent_types(*permanent_types)?,
            }
        }
        [
            Operation::ConstInt {
                out: color_register,
                value: color,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::CantBeBlockedByColors
            && inputs.as_slice() == [*color_register] =>
        {
            StaticRestriction::CantBeBlockedByColors {
                colors: vec![decode_mana_color(*color)?],
            }
        }
        [
            Operation::ConstSubtype {
                out: subtype_register,
                value: subtype,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::LandwalkSubtype
            && inputs.as_slice() == [*subtype_register]
            && subtype == NO_LANDWALK_SUBTYPE =>
        {
            StaticRestriction::LandwalkDoesNotApply
        }
        [
            Operation::ConstSubtype {
                out: subtype_register,
                value: subtype,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::LandwalkSubtype
            && inputs.as_slice() == [*subtype_register]
            && !subtype.trim().is_empty() =>
        {
            StaticRestriction::LandwalkSubtype {
                subtype: subtype.clone(),
            }
        }
        [
            Operation::ConstSubtype {
                out: subtype_register,
                value: subtype,
            },
            Operation::EmitRestriction { kind, inputs },
            Operation::Return,
        ] if *kind == RestrictionKind::SnowLandwalkSubtype
            && inputs.as_slice() == [*subtype_register]
            && !subtype.trim().is_empty() =>
        {
            StaticRestriction::SnowLandwalkSubtype {
                subtype: subtype.clone(),
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(restriction))
}

const ATTACHED_OBJECT_DAMAGE_SOURCE_RUNTIME_VALUE: i64 = -3;

/// Decodes "doesn't untap during your untap step if it has a COUNTER on it".
///
/// The prohibition itself is the plain source restriction. Its condition lives
/// in the program, which queries the source's counters and emits the
/// restriction only while one is there, so no restriction operand names a
/// counter and the untap step keeps one meaning for a stopped source.
fn decode_counter_conditioned_source_untap(
    program: &Program,
) -> Result<Option<StaticRestriction>, StaticRestrictionError> {
    let [
        Operation::AsTarget {
            out: subject,
            input: source,
        },
        Operation::ConstInt {
            out: counter_register,
            value: counter,
        },
        Operation::Query {
            out: count,
            kind: vizier_rules::QueryKind::ObjectCounterCount,
            inputs: query_inputs,
        },
        Operation::ConstInt {
            out: none_register,
            value: 0,
        },
        Operation::CompareInt {
            out: present,
            left,
            right,
            comparison: vizier_rules::IntegerComparison::GreaterThan,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || program.parameters.as_slice() != [*source]
        || !program.captures.is_empty()
        || source.value_type != vizier_rules::ValueType::Object
        || query_inputs.as_slice() != [*subject, *counter_register]
        || (left, right) != (count, none_register)
        || condition != present
        || !else_operations.is_empty()
        || !matches!(
            then_operations.as_slice(),
            [Operation::EmitRestriction { kind, inputs }]
                if inputs.is_empty()
                    && matches!(
                        kind,
                        RestrictionKind::DoesNotUntapSource
                            | RestrictionKind::DoesNotUntapAttachedObject
                    )
        )
    {
        return Err(StaticRestrictionError);
    }
    Ok(Some(
        StaticRestriction::DoesNotUntapDuringControllersUntapStep {
            subject: match then_operations.as_slice() {
                [
                    Operation::EmitRestriction {
                        kind: RestrictionKind::DoesNotUntapAttachedObject,
                        ..
                    },
                ] => UntapRestrictionSubject::AttachedObjectIfSourceCounter {
                    counter: crate::CounterKind::from_runtime_tag(*counter)
                        .ok_or(StaticRestrictionError)?,
                },
                _ => UntapRestrictionSubject::SourceIfCounter {
                    counter: crate::CounterKind::from_runtime_tag(*counter)
                        .ok_or(StaticRestrictionError)?,
                },
            },
        },
    ))
}

fn decode_empty_restriction(operations: &[Operation]) -> Option<StaticRestriction> {
    if let [
        Operation::ConstInt {
            out: life_register,
            value: life,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::ReplaceDrawWithRevealDeniableForLife,
            inputs,
        },
        Operation::Return,
    ] = operations
    {
        return (inputs.as_slice() == [*life_register] && *life > 0)
            .then_some(StaticRestriction::RevealedDrawDeniableForLife { life: *life });
    }
    if let [
        Operation::ConstInt {
            out: life_register,
            value: life,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::OptionalSkipDrawStepGainLife,
            inputs,
        },
        Operation::Return,
    ] = operations
    {
        return (inputs.as_slice() == [*life_register] && *life > 0)
            .then_some(StaticRestriction::OptionalSkipDrawStepGainLife { life: *life });
    }
    let [
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    if !inputs.is_empty() {
        return None;
    }
    if let Some(quality) = LandwalkLandQuality::from_restriction_kind(*kind) {
        return Some(StaticRestriction::LandwalkLandQuality(quality));
    }
    match *kind {
        RestrictionKind::AttacksEachCombatIfAble => {
            Some(StaticRestriction::AttacksEachCombatIfAble)
        }
        RestrictionKind::AssignCombatDamageUsingToughness => {
            Some(StaticRestriction::AssignCombatDamageUsingToughness)
        }
        RestrictionKind::CantBeBlockedExceptByThreeOrMore => {
            Some(StaticRestriction::CantBeBlockedExceptByThreeOrMore)
        }
        RestrictionKind::CantBeBlockedByMoreThanOne => {
            Some(StaticRestriction::CantBeBlockedByMoreThanOne)
        }
        RestrictionKind::CantBeBlockedByWalls => Some(StaticRestriction::CantBeBlockedByWalls),
        RestrictionKind::CantBeBlocked => Some(StaticRestriction::CantBeBlocked),
        RestrictionKind::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent => {
            Some(StaticRestriction::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent)
        }
        RestrictionKind::MayAssignCombatDamageAsUnblocked => {
            Some(StaticRestriction::MayAssignCombatDamageAsUnblocked)
        }
        RestrictionKind::CantBeBlockedByLowerPower => {
            Some(StaticRestriction::CantBeBlockedByLowerPower)
        }
        RestrictionKind::CanBlockOnlyFlying => Some(StaticRestriction::CanBlockOnlyFlying),
        RestrictionKind::BlockableOnlyByWallsOrFlying => {
            Some(StaticRestriction::BlockableOnlyByWallsOrFlying)
        }
        RestrictionKind::ProtectionFromArtifacts => {
            Some(StaticRestriction::ProtectionFromArtifacts)
        }
        RestrictionKind::ProtectionFromInstants => Some(StaticRestriction::ProtectionFromInstants),
        RestrictionKind::CantAttack => Some(StaticRestriction::CantAttack),
        RestrictionKind::CantActivateAbilities => Some(StaticRestriction::CantActivateAbilities),
        RestrictionKind::DoesNotUntapSource => {
            Some(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::Source,
            })
        }
        RestrictionKind::DoesNotUntapAttachedObject => {
            Some(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::AttachedObject,
            })
        }
        RestrictionKind::MayChooseNotToUntapSource => {
            Some(StaticRestriction::MayChooseNotToUntapSource)
        }
        RestrictionKind::PlayersSkipUntapSteps => Some(StaticRestriction::PlayersSkipUntapSteps),
        RestrictionKind::OptionalSkipTurnWhileTapped => {
            Some(StaticRestriction::OptionalSkipTurnWhileTapped)
        }
        RestrictionKind::OptionalSkipDrawDuringDrawStep => {
            Some(StaticRestriction::OptionalSkipDrawDuringDrawStep)
        }
        RestrictionKind::DiscardMayTopdeck => Some(StaticRestriction::EffectDiscardMayTopdeck),
        RestrictionKind::PlayWithHandRevealed => Some(StaticRestriction::PlayWithHandRevealed),
        RestrictionKind::PlayersPlayWithHandsRevealed => {
            Some(StaticRestriction::PlayersHandsRevealed)
        }
        RestrictionKind::ReplaceDrawWithRevealTopCreature => {
            Some(StaticRestriction::ReplaceDrawWithRevealTopCreature)
        }
        RestrictionKind::ControllerHasHexproof => Some(StaticRestriction::ControllerHasHexproof),
        RestrictionKind::CantLoseForLifeTotal => Some(StaticRestriction::CantLoseForLifeTotal),
        RestrictionKind::PlayersCantGainLife => Some(StaticRestriction::PlayersCantGainLife),
        RestrictionKind::OpponentsMustChooseFlagbearer => {
            Some(StaticRestriction::OpponentsMustChooseFlagbearer)
        }
        RestrictionKind::ReplaceLifeGainWithDraw => {
            Some(StaticRestriction::ReplaceLifeGainWithDraw)
        }
        RestrictionKind::RedirectUnblockedCombatDamageToSource => {
            Some(StaticRestriction::RedirectUnblockedCombatDamageToSource)
        }
        RestrictionKind::PlayersCantPlayLands => Some(StaticRestriction::PlayersCantPlayLands),
        RestrictionKind::PermanentsEnterTapped => Some(StaticRestriction::PermanentsEnterTapped),
        RestrictionKind::LandsCantEnterBattlefield => {
            Some(StaticRestriction::LandsCantEnterBattlefield)
        }
        RestrictionKind::SplitSecond => Some(StaticRestriction::SplitSecond),
        RestrictionKind::FlashWithCleanupSacrifice => {
            Some(StaticRestriction::FlashWithCleanupSacrifice)
        }
        RestrictionKind::ExileSourceInsteadOfGraveyard => {
            Some(StaticRestriction::ExileSourceInsteadOfGraveyard)
        }
        RestrictionKind::ExileInstantOrSorceryCardsInsteadOfGraveyard => {
            Some(StaticRestriction::ExileInstantOrSorceryCardsInsteadOfGraveyard)
        }
        RestrictionKind::SpellCantBeCountered => Some(StaticRestriction::SpellCantBeCountered),
        RestrictionKind::ControllerCreatureSpellsCantBeCountered => {
            Some(StaticRestriction::ControllerCreatureSpellsCantBeCountered)
        }
        RestrictionKind::DoubleDamageFromControlledOddManaSources => {
            Some(StaticRestriction::DoubleDamageFromControlledOddManaSources)
        }
        RestrictionKind::OpponentsCantCastSpellsDuringControllersTurn => {
            Some(StaticRestriction::OpponentsCantCastSpellsDuringControllersTurn)
        }
        RestrictionKind::AuraSacrificeForIndestructible => {
            Some(StaticRestriction::AuraSacrificeForIndestructible)
        }
        RestrictionKind::EnchantedCreatureWouldDieReturnToHand => {
            Some(StaticRestriction::EnchantedCreatureWouldDieReturnToHand)
        }
        _ => None,
    }
}

fn decode_permanent_type(value: i64) -> Result<PermanentType, StaticRestrictionError> {
    PermanentType::ALL
        .into_iter()
        .find(|permanent_type| i64::from(permanent_type.runtime_bit()) == value)
        .ok_or(StaticRestrictionError)
}

fn decode_permanent_types(value: i64) -> Result<Vec<PermanentType>, StaticRestrictionError> {
    let mask = u8::try_from(value).map_err(|_| StaticRestrictionError)?;
    let permanent_types = PermanentType::ALL
        .into_iter()
        .filter(|permanent_type| mask & permanent_type.runtime_bit() != 0)
        .collect::<Vec<_>>();
    let known = permanent_types.iter().fold(0_u8, |known, permanent_type| {
        known | permanent_type.runtime_bit()
    });
    (mask != 0 && mask == known)
        .then_some(permanent_types)
        .ok_or(StaticRestrictionError)
}

fn decode_damage_permanent_types(
    permanent_types: i64,
) -> Result<StaticDamageSource, StaticRestrictionError> {
    if permanent_types == 0 {
        Ok(StaticDamageSource::Any)
    } else {
        decode_permanent_types(permanent_types).map(StaticDamageSource::PermanentTypes)
    }
}

fn decode_card_type_damage_restriction(
    operations: &[Operation],
) -> Result<Option<StaticRestriction>, StaticRestrictionError> {
    let [
        Operation::ConstInt {
            out: outcome_register,
            value: outcome,
        },
        Operation::ConstInt {
            out: card_types_register,
            value: card_types,
        },
        Operation::ConstInt {
            out: recipient_register,
            value: recipient,
        },
        Operation::ConstInt {
            out: condition_register,
            value: condition,
        },
        Operation::ConstInt {
            out: value_register,
            value,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = operations
    else {
        return Ok(None);
    };
    if *kind != RestrictionKind::CardTypeDamageInterception
        || inputs.as_slice()
            != [
                *outcome_register,
                *card_types_register,
                *recipient_register,
                *condition_register,
                *value_register,
            ]
    {
        return Ok(None);
    }
    let mask = u8::try_from(*card_types).map_err(|_| StaticRestrictionError)?;
    let known = [
        (1_u8, StaticDamageCardType::Instant),
        (2_u8, StaticDamageCardType::Sorcery),
    ];
    let card_types = known
        .into_iter()
        .filter_map(|(bit, card_type)| (mask & bit != 0).then_some(card_type))
        .collect::<Vec<_>>();
    let known_mask = card_types.iter().fold(0_u8, |mask, card_type| {
        mask | match card_type {
            StaticDamageCardType::Instant => 1,
            StaticDamageCardType::Sorcery => 2,
        }
    });
    if mask == 0 || mask != known_mask {
        return Err(StaticRestrictionError);
    }
    Ok(Some(StaticRestriction::DamageInterception {
        source: StaticDamageSource::CardTypes(card_types),
        recipient: decode_damage_recipient(*recipient)?,
        condition: decode_damage_condition(*condition)?,
        outcome: decode_damage_outcome(*outcome, *value)?,
    }))
}

fn source_tap_condition(value: i64) -> Result<SourceTapCondition, StaticRestrictionError> {
    match value {
        1 => Ok(SourceTapCondition::Any),
        2 => Ok(SourceTapCondition::Tapped),
        3 => Ok(SourceTapCondition::Untapped),
        _ => Err(StaticRestrictionError),
    }
}

#[path = "static_restriction_values.rs"]
mod values;
use values::{basic_land_type, decode_mana_color, decode_mana_colors};
