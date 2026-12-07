//! Typed additional payment costs shared by casting and activation.
use super::{CardTypeId, ManaColor, NumberExpr, PermanentType, SubtypeId, TargetPredicate};

#[allow(
    clippy::large_enum_variant,
    reason = "Additional costs keep their existing inline target predicate representation"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdditionalCostDefinition {
    /// CR 701.59 mandatory graveyard payment, evaluated after choosing targets.
    CollectEvidence(crate::EvidenceRequirement),
    /// Mandatory generic mana cost with artifact and creature tapping assistance (CR 701.67).
    Waterbend(u16),
    /// Optional additional mana granting flash for this casting only.
    Flash(crate::ManaCostExpr),
    RemoveCounters {
        predicate: TargetPredicate,
        counter: crate::CounterKind,
        minimum: u16,
    },
    PutSourceCounters {
        counter: crate::CounterKind,
        count: u16,
    },
    RemoveSourceCounters {
        counter: crate::CounterKind,
        count: NumberExpr,
    },
    /// CR 701.4; the mana alternative and conditional timing belong to this cost.
    Behold {
        subtype: SubtypeId,
        or_pay: Option<u16>,
        grants_flash: bool,
    },
    CraftMaterials(crate::craft::CraftRecipe),
    /// CR 702.57: reveal the activating hand card through the upkeep.
    ForecastReveal {
        /// Preserve the source noun selected by the Oracle selector grammar.
        creature_word: bool,
    },
    /// Reveal the activating hand card and return an unblocked attacker to its owner.
    RevealSourceReturnUnblockedAttacker,
    /// Return an unblocked attacker as part of a spell's sneak alternative cost.
    ReturnUnblockedAttacker,
    /// Sacrifice one artifact, enchantment, or token as a spell's bargain cost.
    SacrificeArtifactEnchantmentOrToken,
    /// Sacrifice one controlled creature whose current power reaches this bound.
    SacrificeCreaturePowerAtLeast(u16),
    SacrificePermanent(TargetPredicate),
    SacrificeAttachedCreature,
    SacrificePermanentWithManaValue {
        predicate: TargetPredicate,
        mana_value: NumberExpr,
    },
    /// Sacrifice one matching permanent or pay the generic mana alternative.
    /// Sacrifice a permanent or pay a typed mana cost.
    SacrificePermanentOrPayMana {
        predicate: TargetPredicate,
        mana: crate::ManaCostExpr,
    },
    SacrificePermanentOrPay {
        predicate: TargetPredicate,
        amount: u16,
    },
    ExilePermanent(TargetPredicate),
    ExileCardFromHand {
        color: ManaColor,
    },
    SacrificeAnotherPermanent(TargetPredicate),
    SacrificePermanents {
        predicate: TargetPredicate,
        count: u16,
    },
    SacrificeAnyNumber(TargetPredicate),
    ReturnPermanentsToHand {
        predicate: TargetPredicate,
        count: NumberExpr,
    },
    /// Put this many -1/-1 counters on one creature the payer controls (CR 701.68).
    Blight(u16),
    DiscardChosenCard,
    DiscardPermanentsOfType {
        count: u16,
        permanent_type: PermanentType,
    },
    SacrificeTokenSubtype(SubtypeId),
    TapAttachedPermanent,
    ExertSource,
    ExileXCardsFromYourGraveyard,
    ExileCardsFromYourGraveyard {
        count: u16,
        exclude_source: bool,
    },
    ExileCardsFromSingleGraveyard {
        count: u16,
        card_types: Vec<CardTypeId>,
    },
    /// Exile the current top card of the activating player's graveyard.
    ExileTopCardOfYourGraveyard,

    TapPermanent(TargetPredicate),
    TapPermanentCount {
        count: u16,
        predicate: TargetPredicate,
    },
    UntapPermanentCount {
        count: u16,
        predicate: TargetPredicate,
    },
    TapCreaturesTotalPower {
        minimum_power: u16,
        exclude_source: bool,
    },
    DiscardLastCardDrawnThisTurn,
    DiscardRandomCards(u16),
    PayLife(NumberExpr),
    GainLife {
        recipient: TargetPredicate,
        amount: NumberExpr,
    },
    DiscardCard {
        color: ManaColor,
        nonmatching: bool,
    },
}
