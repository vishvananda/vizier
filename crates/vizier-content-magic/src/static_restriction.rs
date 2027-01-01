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
pub use damage_operands::{
    CHOSEN_COLOR_SPELL_BIT, PERMANENT_DAMAGE_SOURCE_BIT, UNBLOCKED_CREATURE_DAMAGE_SOURCE,
};
use damage_operands::{
    decode_damage_condition, decode_damage_outcome, decode_damage_recipient, qualify_damage_source,
};
#[cfg(test)]
pub(crate) use damage_validation::attached_redirection_requires_an_unfiltered_controller_damage_replacement;
#[path = "static_restriction_discard.rs"]
mod discard;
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
    Opponents,
    EachPlayer,
}

impl StaticPlayerReference {
    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::SourceController => 1,
            Self::ChosenPlayer => 2,
            Self::Opponents => 3,
            Self::EachPlayer => 4,
        }
    }

    const fn from_runtime_tag(value: i64) -> Option<Self> {
        match value {
            1 => Some(Self::SourceController),
            2 => Some(Self::ChosenPlayer),
            3 => Some(Self::Opponents),
            4 => Some(Self::EachPlayer),
            _ => None,
        }
    }
}

/// The permanents that an untap limit counts (rule 502.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UntapLimited {
    /// `None` counts each permanent.
    pub permanent_type: Option<PermanentType>,
    pub nonbasic: bool,
}

/// The subjects of a per-turn cast limit are resolved from the live source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellLimitSubject {
    EachPlayer,
    Controller,
    EnchantedPlayer,
}

impl SpellLimitSubject {
    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::EachPlayer => 1,
            Self::Controller => 2,
            Self::EnchantedPlayer => 3,
        }
    }

    const fn from_runtime_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::EachPlayer),
            2 => Some(Self::Controller),
            3 => Some(Self::EnchantedPlayer),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaximumHandSize {
    Unlimited,
    Fixed(u16),
    Adjust(i32),
    /// The number of counters of one kind on the source of the rule.
    SourceCounters(crate::CounterKind),
    /// This number less the number of card types among cards in the
    /// graveyard of the controller of the rule.
    LessGraveyardCardTypes(u16),
}

impl MaximumHandSize {
    pub const UNLIMITED_RUNTIME_VALUE: i64 = -1;
    // Preserve the original -1 and u16 encodings. A signed adjustment
    // occupies a separate interval, including a reduction by one.
    const ADJUSTMENT_BASE: i64 = 1 << 32;
    const COUNTERS_BASE: i64 = 2 << 32;
    const CARD_TYPES_BASE: i64 = 3 << 32;

    #[must_use]
    pub fn runtime_value(self) -> i64 {
        match self {
            Self::Unlimited => Self::UNLIMITED_RUNTIME_VALUE,
            Self::Fixed(value) => i64::from(value),
            Self::Adjust(delta) => Self::ADJUSTMENT_BASE + i64::from(delta),
            Self::SourceCounters(kind) => Self::COUNTERS_BASE + kind.runtime_tag(),
            Self::LessGraveyardCardTypes(value) => Self::CARD_TYPES_BASE + i64::from(value),
        }
    }

    fn from_runtime_value(value: i64) -> Option<Self> {
        if value == Self::UNLIMITED_RUNTIME_VALUE {
            return Some(Self::Unlimited);
        }
        if let Ok(fixed) = u16::try_from(value) {
            return Some(Self::Fixed(fixed));
        }
        if value >= Self::CARD_TYPES_BASE {
            return u16::try_from(value - Self::CARD_TYPES_BASE)
                .ok()
                .map(Self::LessGraveyardCardTypes);
        }
        if value >= Self::COUNTERS_BASE {
            return crate::CounterKind::from_runtime_tag(value - Self::COUNTERS_BASE)
                .map(Self::SourceCounters);
        }
        i32::try_from(value.checked_sub(Self::ADJUSTMENT_BASE)?)
            .ok()
            .map(Self::Adjust)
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
    /// A spell of one of these card types that has the color chosen for the
    /// rule's source.
    ChosenColorSpells(Vec<StaticDamageCardType>),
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
    /// The controller and each other permanent that they control.
    ControllerAndOtherPermanents,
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
    /// Combat damage only, while the source is untapped.
    SourceUntappedCombat,
}

impl StaticDamageCondition {
    /// Whether the rule changes combat damage only.
    #[must_use]
    pub const fn combat_only(self) -> bool {
        match self {
            Self::CombatOnly | Self::SourceUntappedCombat => true,
            Self::Always
            | Self::SourceAttacking
            | Self::SourceUntapped
            | Self::AttachedObjectNotEnchantment => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticDamageOutcome {
    /// The final player recipient takes this damage as if the source had
    /// infect (rules 120.3b, 702.90b). The source gains no ability.
    AsInfect,
    Prevent,
    RedirectToSource,
    RedirectToAttachedObject,
    RedirectToAttachedObjectController,
    /// The damage is dealt to the controller of its source (rule 614.9).
    RedirectToSourceController,
    ControllerLifeFloor {
        minimum: i64,
    },
    /// Sources of these colors deal damage as colorless sources. Decoded from
    /// its own restriction kind, never from a damage-interception program.
    ColorlessSourceForColors {
        mask: u8,
    },
}

/// One input of the predicate of a block rule, as its source gives it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BlockOperand {
    Word(String),
    Player(vizier_core::PlayerId),
    Number(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaticRestriction {
    /// A combat rule about what a player controls or is (rules 508.1c and
    /// 509.1b). `you` controls the source of the rule.
    ByPlayer {
        rule: vizier_rules::PlayerCombatRule,
        predicate: Option<vizier_rules::ObjectPredicate>,
        operands: Vec<BlockOperand>,
        you: vizier_core::PlayerId,
    },
    /// A block rule over the shared predicate, with the inputs that the
    /// source of the rule gives now (rule 509.1b). With `BlockByAffected`
    /// the predicate describes the attackers that the object can't block;
    /// with `BlockAffected`, the blockers that can't block the object; with
    /// `RequireBlockBy`, the blockers that must block it.
    DescribedBlock {
        act: vizier_rules::ProhibitedAct,
        predicate: vizier_rules::ObjectPredicate,
        operands: Vec<BlockOperand>,
    },
    /// The ability holds a typed rule about how often abilities trigger.
    TriggerRule,
    /// The ability's condition program says who can cast the spell now.
    CastOnlyIf,
    /// The ability's condition program says what the spell keeps as its
    /// casting is completed.
    HeldAsCast,
    /// The ability's condition program says who can cast the spell as though
    /// it had flash.
    FlashIfCondition,
    Dredge {
        count: u32,
    },
    /// A power adjustment only for the named total-power payments.
    TapPowerBonus {
        crew: u16,
        saddle: u16,
    },
    AdditionalBlockCapacity {
        additional: u16,
    },
    /// One additional block per Equipment currently attached to the source.
    BlockCapacityPerEquipment,
    CanBlockAnyNumber,
    CantAttackUnlessDefenderControlsBasicLand {
        land_type: BasicLandType,
    },
    CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast {
        minimum_power: i64,
    },
    CantAttack,
    /// The object can't attack its owner (rule 508.1c).
    CantAttackOwner,
    /// The object can't attack its owner or a planeswalker that its owner
    /// controls (rule 508.1c).
    CantAttackOwnerOrPlaneswalkers,
    /// The object can't attack a player that it was declared to attack this
    /// turn (rules 508.1c and 508.3e).
    CantAttackPlayerItAttacked,
    CantActivateAbilities,
    AttacksEachCombatIfAble,
    AssignCombatDamageUsingToughness,
    /// Lethal damage to this creature is measured against its power.
    LethalDamageUsesPower,
    CantBeBlocked,
    CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent,
    MayAssignCombatDamageAsUnblocked,
    CantBeBlockedByLowerPower,
    CantBeBlockedExceptByThreeOrMore,
    BlockedOnlyByAll,
    CantBeBlockedByMoreThanOne,
    CantBeBlockedByGreaterPower,
    CantBeBlockedByWalls,
    /// The attacking player declares the blocks (rule 509.1a).
    AttackingPlayerChoosesBlocks,
    /// A resolution fixes the direction. A permanent reads its latest choice.
    AttackInChosenDirection(Option<crate::SeatDirection>),
    /// The controller of the source assigns the combat damage of the
    /// creatures that attack them.
    DefenderAssignsAttackersDamage,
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
        permanents: UntapLimited,
        /// The players whose untap steps the limit binds.
        players: StaticPlayerReference,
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
    /// A life gain of the controller is that many times as large.
    MultiplyLifeGain {
        factor: i64,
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
    /// This card enters instead of being put into its owner's graveyard
    /// when a spell or ability of an opponent makes its owner discard it,
    /// with `amount` counters of the kind `counter`.
    OpponentDiscardToBattlefield {
        amount: i64,
        counter: i64,
    },
    /// Damage dealt to the controller does not cause them to lose life.
    ControllerDamageKeepsLife,
    /// "You gain life rather than lose life from radiation."
    ControllerGainsLifeFromRadiation,
    ControllerHasHexproof,
    PlayersHaveHexproof,
    /// The spells and abilities of the controller ignore the hexproof of the
    /// controller's opponents.
    ControllerIgnoresOpponentsHexproof,
    /// As above, for the creatures of the opponents alone.
    ControllerIgnoresOpponentsCreatureHexproof,
    /// The controller can't be the target of spells or abilities (rule
    /// 702.18a).
    ControllerHasShroud,
    /// A permission for the affected player. Only mana from activations
    /// authorized by this permission bears the spending condition.
    TapOthersForMana {
        permanent: crate::PermanentType,
        payments: u8,
    },
    /// "You have protection from ..." (rule 702.16).
    ControllerHasProtection(Box<crate::PlayerProtectionQuality>),
    /// No card in a graveyard can be the target of a spell or an ability
    /// (rule 115.4).
    GraveyardCardsCantBeTargeted,
    /// These players do not lose unspent mana of these types as steps and
    /// phases end (rule 500.5). Bit `n` of `types` is the type `n` of white,
    /// blue, black, red, green and colorless.
    KeepsUnspentMana {
        players: vizier_rules::ProhibitedPlayers,
        types: u8,
    },
    /// Unspent mana that these players would lose becomes this type, with the
    /// same numbering (rules 106.4 and 614.1a).
    UnspentManaBecomes {
        players: vizier_rules::ProhibitedPlayers,
        mana_type: u8,
    },
    /// Added once to each devotion total of the source's controller (rule 700.5).
    ControllerDevotionBonus {
        amount: u32,
    },
    /// The controller of the source gets one more ballot in each vote (rule
    /// 701.38). An optional one may be left empty.
    AdditionalVote {
        optional: bool,
    },
    CantLoseForLifeTotal,
    /// The planeswalkers of the source's controller stay on the battlefield
    /// with zero loyalty.
    ControllerPlaneswalkersKeepZeroLoyalty,
    /// "If you would lose the game, instead ...": the event body of the
    /// ability runs in place of the loss (rule 614.1a).
    ReplaceGameLossWithBody,
    /// "If a creature you control would explore, instead ...": the event body
    /// of the ability runs in place of the action (rule 614.1a). `alone` says
    /// that the body is only that action again.
    ReplaceActionWithBody {
        action: crate::ReplacedAction,
        alone: bool,
    },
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
    SpellLimitPerTurn {
        subject: SpellLimitSubject,
        maximum: u16,
    },
    LandsCantEnterBattlefield,
    /// The permanent, or each permanent for a rule of its source, can't
    /// phase in (rule 101.2).
    CantPhaseIn,
    CantPhaseOut,
    SplitSecond,
    FlashWithCleanupSacrifice,
    SpellCantBeCountered,
    /// The mana that can pay for this spell (CR 601.2h).
    SpellPaidOnlyWith(crate::SpellManaSource),
    ControllerCreatureSpellsCantBeCountered,
    DoubleDamageFromControlledOddManaSources,
    OpponentsCantCastSpellsDuringControllersTurn,
    OpponentsCantCastSpellsWithManaValueAtMost {
        maximum: u32,
    },
    /// A prohibition of one act by described players (rule 101.2). A spell
    /// prohibition reads `predicate` against the spell as it is cast, and
    /// `words` holds the subtypes that its inputs name, by position.
    Prohibition {
        act: vizier_rules::ProhibitedAct,
        predicate: Option<vizier_rules::ObjectPredicate>,
        words: Vec<String>,
    },
    /// What the spells of described players can do (rule 601.3b). `predicate`
    /// reads each spell as it is cast, and `words` holds the subtypes that
    /// its inputs name, by position.
    SpellRule {
        rule: vizier_rules::StandingSpells,
        changes: Vec<vizier_rules::SpellChange>,
        predicate: Option<vizier_rules::ObjectPredicate>,
        words: Vec<String>,
        /// A verified read evaluated for each cast, when the predicate names it.
        bound: Option<crate::RuleOperand>,
    },
    /// A casting ability of the card that has this ability.
    CastingAbility(crate::GrantedCasting),
    OpponentsPermanentTypesEnterTapped {
        permanent_types: Vec<PermanentType>,
    },
    PermanentsEnterTapped,
    PermanentTypesEnterTapped {
        permanent_types: Vec<PermanentType>,
    },
    PlayersHandsRevealed,
    /// The opponents of the source's controller play with their hands
    /// revealed.
    OpponentsHandsRevealed,
    /// Every player plays with the top card of their library revealed.
    PlayersTopCardsRevealed,
    /// The controller reveals the first card they draw in a turn, and the
    /// linked abilities of the source see it (rule 607).
    RevealFirstDraw {
        own_turns_only: bool,
        /// The player chooses whether to reveal the card.
        optional: bool,
    },
    RevealedDrawDeniableForLife {
        life: i64,
    },
    DamageSourceColorOverride {
        colors: Vec<ManaColor>,
    },
    OpponentsMustChooseFlagbearer,
    /// A typed change of damage before it is dealt (rules 614.1a and 615.1).
    DamageRule(Box<crate::StaticDamageRule>),
    /// A short body happens in place of a described player's draw.
    DrawRule(Box<vizier_rules::DrawRule>),
    /// An object that would be put into a graveyard is exiled instead.
    GraveyardExile(Box<crate::StaticGraveyardExile>),
    /// This object is put into its owner's library instead of dying.
    DyingSourceToLibrary {
        bottom: bool,
    },
    /// The named players can't draw more than `maximum` cards each turn
    /// (rules 101.2 and 121.1).
    DrawLimitPerTurn {
        subject: StaticPlayerReference,
        maximum: u16,
    },
    /// This card is revealed and shuffled into its owner's library instead of
    /// being put into a graveyard from anywhere.
    SourceToLibraryShuffled,
    /// This permanent is exiled instead of leaving the battlefield to any
    /// other zone.
    SourceLeavesBattlefieldExile,
    /// All counter kinds follow the source except into a hand or library.
    CountersFollowBetweenZones,
    /// "If this creature would be destroyed, regenerate it."
    RegeneratesWhenDestroyed,
    /// "If another creature you control with a +1/+1 counter on it would be
    /// destroyed, instead remove the counters and heal it."
    CountersReplaceDestruction,
    /// The named players skip each extra turn that they would begin.
    SkipExtraTurns {
        subject: StaticPlayerReference,
    },
    /// The controller rolls one die more and ignores the lowest roll.
    RollExtraDie,
    /// The life gain of the controller's opponents, or of each player, does
    /// not happen. With `loses`, that much life is lost instead. With
    /// `own_effect`, the rule reads only a gain that a spell or ability of
    /// the gaining player causes.
    ReplaceLifeGain {
        each_player: bool,
        loses: bool,
        own_effect: bool,
    },
    /// Counters about to be put, or tokens about to be created, in another
    /// number or kind (rules 614.1a and 616.1).
    CountRule(Box<crate::StaticCountRule>),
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
    if program.kind == ProgramKind::ContinuousContribution
        && let Some(restriction) = crate::static_count_rule::decode(program)
    {
        // A permanent has no creation identity to retire after one use.
        if matches!(&restriction, Ok(StaticRestriction::CountRule(body))
            if body.rule.event == vizier_rules::CountEvent::NextEntry)
        {
            return Err(StaticRestrictionError);
        }
        return restriction;
    }
    if let Some(restriction) = decode_counter_conditioned_source_untap(program)? {
        return Ok(restriction);
    }
    // A counted spell rule can require state queries; its decoder checks its
    // own program kind, captures, read prefix, and capability declaration.
    if !program.required_capabilities.is_empty()
        && let Some(restriction) = crate::static_spell_rule::restriction(program)
    {
        return restriction;
    }
    if program.kind != ProgramKind::ContinuousContribution || !program.captures.is_empty() {
        return Err(StaticRestrictionError);
    }
    // A graveyard replacement can query its source's current attachment.
    // Its decoder checks the exact capabilities for each input shape.
    if let Some(restriction) = crate::static_graveyard_exile::restriction(program) {
        return restriction;
    }
    if !program.required_capabilities.is_empty() {
        return Err(StaticRestrictionError);
    }
    // A prohibition can bind its source, whose choice its filter reads.
    if let Some(restriction) = crate::static_prohibition::restriction(program) {
        return restriction;
    }
    if let Some(restriction) = crate::static_spell_rule::restriction(program) {
        return restriction;
    }
    if let Some(restriction) = crate::static_player_protection::restriction(program) {
        return restriction;
    }
    if let Some(grant) = crate::casting_grant::restriction(&program.operations) {
        return Ok(StaticRestriction::CastingAbility(grant));
    }
    // A damage rule can bind its controller and its source.
    if let Some(restriction) = crate::static_damage_rule::restriction(program) {
        return restriction;
    }
    if !program.parameters.is_empty() {
        return Err(StaticRestrictionError);
    }
    if let Some(restriction) = decode_mandatory_draw_skip(&program.operations) {
        return Ok(restriction);
    }
    if let Some(restriction) = decode_empty_restriction(&program.operations) {
        return Ok(restriction);
    }
    if let Some(restriction) = crate::static_action_rule::restriction(&program.operations) {
        return restriction;
    }
    if let Some(restriction) = crate::static_additional_vote::restriction(&program.operations) {
        return restriction;
    }
    if let Some(restriction) = crate::static_spell_payment::restriction(&program.operations) {
        return restriction;
    }
    if let Some(restriction) = crate::static_unspent_mana::restriction(&program.operations) {
        return restriction;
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
    if let Some(restriction) = discard::decode(operations) {
        return restriction;
    }
    if let Some(restriction) = crate::static_draw_rule::decode(operations) {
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
                permanents: UntapLimited {
                    permanent_type: Some(permanent_type),
                    nonbasic: false,
                },
                players: StaticPlayerReference::EachPlayer,
                maximum,
                source_tap_condition: source_tap_condition(*source_condition)?,
            })
        }
        [
            Operation::ConstInt {
                out: type_register,
                value: permanent_type,
            },
            Operation::ConstInt {
                out: nonbasic_register,
                value: nonbasic,
            },
            Operation::ConstInt {
                out: players_register,
                value: players,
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
        ] if *kind == RestrictionKind::UntapMaximumOf
            && inputs.as_slice()
                == [
                    *type_register,
                    *nonbasic_register,
                    *players_register,
                    *maximum_register,
                    *source_condition_register,
                ] =>
        {
            let permanent_type = match *permanent_type {
                0 => None,
                bit => Some(decode_permanent_type(bit)?),
            };
            let nonbasic = match *nonbasic {
                0 => false,
                1 => true,
                _ => return Err(StaticRestrictionError),
            };
            let players = StaticPlayerReference::from_runtime_tag(*players)
                .filter(|players| *players != StaticPlayerReference::ChosenPlayer)
                .ok_or(StaticRestrictionError)?;
            let maximum = u16::try_from(*maximum)
                .ok()
                .filter(|maximum| *maximum > 0)
                .ok_or(StaticRestrictionError)?;
            Ok(StaticRestriction::UntapMaximum {
                permanents: UntapLimited {
                    permanent_type,
                    nonbasic,
                },
                players,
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
            Operation::EmitRestriction {
                kind: RestrictionKind::BlockCapacityPerEquipment,
                inputs,
            },
            Operation::Return,
        ] if inputs.is_empty() => Ok(Some(StaticRestriction::BlockCapacityPerEquipment)),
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
            Operation::ConstInt { out: kind, value },
            Operation::ConstInt {
                out: spend,
                value: payments,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::TapOthersForMana,
                inputs,
            },
            Operation::Return,
        ] if inputs.as_slice() == [*kind, *spend]
            && *value == i64::from(crate::PermanentType::Land.runtime_bit())
            && *payments == i64::from(crate::ManaPayments::CAST) =>
        {
            Ok(Some(StaticRestriction::TapOthersForMana {
                permanent: crate::PermanentType::Land,
                payments: crate::ManaPayments::CAST,
            }))
        }
        [
            Operation::ConstInt { out, value },
            Operation::EmitRestriction {
                kind: RestrictionKind::ControllerDevotionBonus,
                inputs,
            },
            Operation::Return,
        ] if inputs.as_slice() == [*out] && *value > 0 => {
            let amount = u32::try_from(*value).map_err(|_| StaticRestrictionError)?;
            Ok(Some(StaticRestriction::ControllerDevotionBonus { amount }))
        }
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
                out: players,
                value: subject,
            },
            Operation::ConstInt {
                out: amount,
                value: maximum,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::SpellLimitPerTurn,
                inputs,
            },
            Operation::Return,
        ] if inputs.as_slice() == [*players, *amount] => {
            let subject =
                SpellLimitSubject::from_runtime_tag(*subject).ok_or(StaticRestrictionError)?;
            let maximum = u16::try_from(*maximum).map_err(|_| StaticRestrictionError)?;
            Ok(Some(StaticRestriction::SpellLimitPerTurn {
                subject,
                maximum,
            }))
        }
        [
            Operation::ConstInt {
                out: players,
                value: subject,
            },
            Operation::ConstInt {
                out: amount,
                value: maximum,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::DrawLimitPerTurn,
                inputs,
            },
            Operation::Return,
        ] if inputs.as_slice() == [*players, *amount] => {
            let subject =
                StaticPlayerReference::from_runtime_tag(*subject).ok_or(StaticRestrictionError)?;
            if !matches!(
                subject,
                StaticPlayerReference::EachPlayer
                    | StaticPlayerReference::Opponents
                    | StaticPlayerReference::SourceController
            ) {
                return Err(StaticRestrictionError);
            }
            let maximum = u16::try_from(*maximum).map_err(|_| StaticRestrictionError)?;
            Ok(Some(StaticRestriction::DrawLimitPerTurn {
                subject,
                maximum,
            }))
        }
        [
            Operation::ConstInt {
                out: players,
                value: subject,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::SkipExtraTurns,
                inputs,
            },
            Operation::Return,
        ] if inputs.as_slice() == [*players] => {
            let subject =
                StaticPlayerReference::from_runtime_tag(*subject).ok_or(StaticRestrictionError)?;
            if !matches!(
                subject,
                StaticPlayerReference::EachPlayer | StaticPlayerReference::Opponents
            ) {
                return Err(StaticRestrictionError);
            }
            Ok(Some(StaticRestriction::SkipExtraTurns { subject }))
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
                out: a,
                value: crew,
            },
            Operation::ConstInt {
                out: b,
                value: saddle,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::TapPowerBonus,
                inputs,
            },
            Operation::Return,
        ] if inputs.as_slice() == [*a, *b] => {
            let crew = u16::try_from(*crew).map_err(|_| StaticRestrictionError)?;
            let saddle = u16::try_from(*saddle).map_err(|_| StaticRestrictionError)?;
            if crew == 0 && saddle == 0 || crew != 0 && saddle != 0 && crew != saddle {
                return Err(StaticRestrictionError);
            }
            Ok(Some(StaticRestriction::TapPowerBonus { crew, saddle }))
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
            out: first,
            value: each_player @ (0 | 1),
        },
        Operation::ConstInt {
            out: second,
            value: loses @ (0..=2),
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::ReplaceLifeGain,
            inputs,
        },
        Operation::Return,
    ] = operations
    {
        return (inputs.as_slice() == [*first, *second]).then_some(
            StaticRestriction::ReplaceLifeGain {
                each_player: *each_player == 1,
                loses: *loses != 0,
                own_effect: *loses == 2,
            },
        );
    }
    if let [
        Operation::EmitRestriction {
            kind: RestrictionKind::SourceToLibraryShuffled,
            inputs,
        },
        Operation::Return,
    ] = operations
    {
        return inputs
            .is_empty()
            .then_some(StaticRestriction::SourceToLibraryShuffled);
    }
    if let [
        Operation::EmitRestriction {
            kind: RestrictionKind::SourceLeavesBattlefieldExile,
            inputs,
        },
        Operation::Return,
    ] = operations
    {
        return inputs
            .is_empty()
            .then_some(StaticRestriction::SourceLeavesBattlefieldExile);
    }
    if let [
        Operation::EmitRestriction {
            kind: RestrictionKind::CountersReplaceDestruction,
            inputs,
        },
        Operation::Return,
    ] = operations
    {
        return inputs
            .is_empty()
            .then_some(StaticRestriction::CountersReplaceDestruction);
    }
    if let [
        Operation::EmitRestriction {
            kind: RestrictionKind::RegeneratesWhenDestroyed,
            inputs,
        },
        Operation::Return,
    ] = operations
    {
        return inputs
            .is_empty()
            .then_some(StaticRestriction::RegeneratesWhenDestroyed);
    }
    if let [
        Operation::ConstInt {
            out: register,
            value: bottom @ (0 | 1),
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::DyingSourceToLibrary,
            inputs,
        },
        Operation::Return,
    ] = operations
    {
        return (inputs.as_slice() == [*register]).then_some(
            StaticRestriction::DyingSourceToLibrary {
                bottom: *bottom == 1,
            },
        );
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
        RestrictionKind::LethalDamageUsesPower => Some(StaticRestriction::LethalDamageUsesPower),
        RestrictionKind::BlockedOnlyByAll => Some(StaticRestriction::BlockedOnlyByAll),
        RestrictionKind::CountersFollowBetweenZones => {
            Some(StaticRestriction::CountersFollowBetweenZones)
        }
        RestrictionKind::CantBeBlockedExceptByThreeOrMore => {
            Some(StaticRestriction::CantBeBlockedExceptByThreeOrMore)
        }
        RestrictionKind::CantBeBlockedByMoreThanOne => {
            Some(StaticRestriction::CantBeBlockedByMoreThanOne)
        }
        RestrictionKind::CantBeBlockedByGreaterPower => {
            Some(StaticRestriction::CantBeBlockedByGreaterPower)
        }
        RestrictionKind::CantBeBlockedByWalls => Some(StaticRestriction::CantBeBlockedByWalls),
        RestrictionKind::DefenderAssignsAttackersDamage => {
            Some(StaticRestriction::DefenderAssignsAttackersDamage)
        }
        RestrictionKind::AttackInChosenDirection => {
            Some(StaticRestriction::AttackInChosenDirection(None))
        }
        RestrictionKind::AttackingPlayerChoosesBlocks => {
            Some(StaticRestriction::AttackingPlayerChoosesBlocks)
        }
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
        RestrictionKind::CantAttackOwner => Some(StaticRestriction::CantAttackOwner),
        RestrictionKind::CantAttackOwnerOrPlaneswalkers => {
            Some(StaticRestriction::CantAttackOwnerOrPlaneswalkers)
        }
        RestrictionKind::CantAttackPlayerItAttacked => {
            Some(StaticRestriction::CantAttackPlayerItAttacked)
        }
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
        RestrictionKind::RevealFirstDrawEachTurn => Some(StaticRestriction::RevealFirstDraw {
            own_turns_only: false,
            optional: false,
        }),
        RestrictionKind::RevealFirstDrawOnOwnTurns => Some(StaticRestriction::RevealFirstDraw {
            own_turns_only: true,
            optional: false,
        }),
        RestrictionKind::MayRevealFirstDrawEachTurn => Some(StaticRestriction::RevealFirstDraw {
            own_turns_only: false,
            optional: true,
        }),
        RestrictionKind::OptionalSkipDrawDuringDrawStep => {
            Some(StaticRestriction::OptionalSkipDrawDuringDrawStep)
        }
        RestrictionKind::DiscardMayTopdeck => Some(StaticRestriction::EffectDiscardMayTopdeck),
        RestrictionKind::PlayWithHandRevealed => Some(StaticRestriction::PlayWithHandRevealed),
        RestrictionKind::PlayersPlayWithHandsRevealed => {
            Some(StaticRestriction::PlayersHandsRevealed)
        }
        RestrictionKind::OpponentsPlayWithHandsRevealed => {
            Some(StaticRestriction::OpponentsHandsRevealed)
        }
        RestrictionKind::PlayersPlayWithTopCardsRevealed => {
            Some(StaticRestriction::PlayersTopCardsRevealed)
        }
        RestrictionKind::ReplaceDrawWithRevealTopCreature => {
            Some(StaticRestriction::ReplaceDrawWithRevealTopCreature)
        }
        RestrictionKind::RollExtraDieIgnoreLowest => Some(StaticRestriction::RollExtraDie),
        RestrictionKind::ControllerDamageKeepsLife => {
            Some(StaticRestriction::ControllerDamageKeepsLife)
        }
        RestrictionKind::ControllerGainsLifeFromRadiation => {
            Some(StaticRestriction::ControllerGainsLifeFromRadiation)
        }
        RestrictionKind::ControllerHasHexproof => Some(StaticRestriction::ControllerHasHexproof),
        RestrictionKind::PlayersHaveHexproof => Some(StaticRestriction::PlayersHaveHexproof),
        RestrictionKind::ControllerIgnoresOpponentsCreatureHexproof => {
            Some(StaticRestriction::ControllerIgnoresOpponentsCreatureHexproof)
        }
        RestrictionKind::ControllerIgnoresOpponentsHexproof => {
            Some(StaticRestriction::ControllerIgnoresOpponentsHexproof)
        }
        RestrictionKind::ControllerHasShroud => Some(StaticRestriction::ControllerHasShroud),
        RestrictionKind::GraveyardCardsCantBeTargeted => {
            Some(StaticRestriction::GraveyardCardsCantBeTargeted)
        }
        RestrictionKind::CantLoseForLifeTotal => Some(StaticRestriction::CantLoseForLifeTotal),
        RestrictionKind::ControllerPlaneswalkersKeepZeroLoyalty => {
            Some(StaticRestriction::ControllerPlaneswalkersKeepZeroLoyalty)
        }
        RestrictionKind::ReplaceGameLossWithBody => {
            Some(StaticRestriction::ReplaceGameLossWithBody)
        }
        RestrictionKind::PlayersCantGainLife => Some(StaticRestriction::PlayersCantGainLife),
        RestrictionKind::OpponentsMustChooseFlagbearer => {
            Some(StaticRestriction::OpponentsMustChooseFlagbearer)
        }
        RestrictionKind::TriggerRule => Some(StaticRestriction::TriggerRule),
        RestrictionKind::CastOnlyIf => Some(StaticRestriction::CastOnlyIf),
        RestrictionKind::HeldAsCast => Some(StaticRestriction::HeldAsCast),
        RestrictionKind::FlashIfCondition => Some(StaticRestriction::FlashIfCondition),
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
        RestrictionKind::SpellCantBeCountered => Some(StaticRestriction::SpellCantBeCountered),
        RestrictionKind::CantPhaseIn => Some(StaticRestriction::CantPhaseIn),
        RestrictionKind::CantPhaseOut => Some(StaticRestriction::CantPhaseOut),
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
    let mut mask = u8::try_from(*card_types).map_err(|_| StaticRestrictionError)?;
    let chosen_color = mask & CHOSEN_COLOR_SPELL_BIT != 0;
    mask &= !CHOSEN_COLOR_SPELL_BIT;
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
    let source = if chosen_color {
        StaticDamageSource::ChosenColorSpells(card_types)
    } else {
        StaticDamageSource::CardTypes(card_types)
    };
    let outcome = decode_damage_outcome(*outcome, *value)?;
    if outcome == StaticDamageOutcome::AsInfect {
        return Err(StaticRestrictionError);
    }
    Ok(Some(StaticRestriction::DamageInterception {
        source,
        recipient: decode_damage_recipient(*recipient)?,
        condition: decode_damage_condition(*condition)?,
        outcome,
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

#[cfg(test)]
#[path = "static_restriction_block_capacity_tests.rs"]
mod block_capacity_per_equipment_tests;

#[cfg(test)]
mod lethal_damage_uses_power_tests {
    use super::*;
    use vizier_rules::{Register, ValueType};

    #[test]
    fn empty_restriction_accepts_only_the_unit_shape() {
        let make = |inputs| Operation::EmitRestriction {
            kind: RestrictionKind::LethalDamageUsesPower,
            inputs,
        };
        assert_eq!(
            decode_empty_restriction(&[make(vec![]), Operation::Return]),
            Some(StaticRestriction::LethalDamageUsesPower)
        );
        assert_eq!(
            decode_empty_restriction(&[
                make(vec![Register::new(0, ValueType::Int)]),
                Operation::Return,
            ]),
            None
        );
    }
}
