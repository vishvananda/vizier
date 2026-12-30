use super::TargetSpecPredicate;
use crate::{ManaColor, NumberExpr};

#[allow(
    clippy::large_enum_variant,
    reason = "Compound costs keep their existing inline target predicate representation"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdditionalCostExtension {
    /// A one-unit cost whose number the announced X fixes.
    Counted {
        each: Box<AdditionalCostSpec>,
        amount: vizier_content_magic::CostAmount,
        /// The generic mana that each one takes off the total cost.
        reduces: u16,
    },
    CollectEvidence(vizier_content_magic::EvidenceRequirement),
    /// Mandatory generic mana cost with artifact and creature tapping assistance (CR 701.67).
    Waterbend(u16),
    /// Pay counters from the activating player.
    PayPlayerCounters {
        counter: crate::CounterKind,
        count: u16,
    },
    /// Optional additional mana granting flash for this casting only.
    Flash(crate::ManaCostExpr),
    /// CR 701.59: exile a graveyard subset whose total mana value reaches the threshold.
    /// CR 701.4 witness, optional mana alternative and conditional flash.
    Behold {
        quality: vizier_content_magic::BeholdQuality<String>,
        or_pay: Option<u16>,
        grants_flash: bool,
        /// "Reveal a card from your hand": no permanent can be chosen.
        hand_only: bool,
        /// The beheld object is exiled with the spell.
        exiled: bool,
    },
    CraftMaterials(vizier_content_magic::craft::CraftRecipe<String>),
    /// CR 702.57: reveal the activating hand card through the upkeep.
    ForecastReveal {
        /// Preserve the source noun selected by the Oracle selector grammar.
        creature_word: bool,
    },
    /// Reveal the activating hand card and return an unblocked attacker to its owner.
    RevealSourceReturnUnblockedAttacker,
    SacrificePermanentWithManaValue {
        predicate: TargetSpecPredicate,
        mana_value: NumberExpr,
    },
    /// Sacrifice a permanent or pay a typed mana cost.
    SacrificePermanentOrPayMana {
        predicate: TargetSpecPredicate,
        mana: crate::ManaCostExpr,
    },
    SacrificePermanentOrPay {
        predicate: TargetSpecPredicate,
        amount: u16,
    },
    SacrificeAnotherPermanent(TargetSpecPredicate),
    SacrificePermanents {
        predicate: TargetSpecPredicate,
        count: u16,
    },
    SacrificeAnyNumber(TargetSpecPredicate),
    ReturnPermanentsToHand {
        predicate: TargetSpecPredicate,
        count: NumberExpr,
    },
    /// Exile the announced X cards from the caster's graveyard.
    ExileXCardsFromYourGraveyard,
    /// Discard the announced X cards. `None` admits any card.
    DiscardXCards(Option<vizier_content_magic::PermanentType>),
    ExileCardsFromYourGraveyard {
        count: u16,
        /// A card must have at least one of these types. Empty admits any card.
        card_types: Vec<vizier_content_magic::RegionCardType>,
        exclude_source: bool,
    },
    ExileCardsFromSingleGraveyard {
        count: u16,
        permanent_types: Vec<crate::PermanentType>,
    },
    ExileTopCardOfYourGraveyard,
    /// Exile the top card of this type in the payer's graveyard.
    ExileTopTypedCardOfYourGraveyard(crate::PermanentType),
    /// Exile exactly the topmost matching cards, skipping other colors.
    ExileTopColoredCardsFromYourGraveyard {
        count: u16,
        color: ManaColor,
        exclude_source: bool,
    },
    /// Put this many cards of the payer's graveyard on the bottom of the
    /// library, or with `source` this card.
    GraveyardCardsToLibraryBottom {
        count: u16,
        source: bool,
    },
    SacrificeGrantingObject,
    UnattachGrantingObject,
    TapGrantingObject,
    ExileGrantingObject,
    PutOpponentExiledCardIntoGraveyard,
    /// One card that is exiled with the source, to its owner's graveyard.
    PutExiledWithSourceIntoGraveyard {
        creature: bool,
    },
    /// Put this many -1/-1 counters on one creature the payer controls (CR 701.68).
    Blight(u16),
    /// "Blight X": the announced X is the number of counters.
    BlightX,
    /// Discard the entire hand as one cost, including an empty hand.
    DiscardHand,
    /// Each other player gains this much life.
    EachOtherPlayerGainsLife(u16),
    DiscardChosenCard,
    PutHandCardOnLibraryTop,
    DiscardPermanentsOfType {
        count: u16,
        permanent_type: crate::PermanentType,
    },
    SacrificeTokenSubtype(String),
    /// Discard this many cards from hand that the object predicate accepts.
    DiscardMatching {
        count: u16,
        object: crate::ability_spec::SelectionPredicateSpec,
    },
    /// Remove this many counters of one kind from permanents the payer
    /// controls and chooses. A permanent chosen twice loses two.
    RemoveCountersExact {
        predicate: TargetSpecPredicate,
        counter: vizier_content_magic::CounterKind,
        count: u16,
    },
    /// Move this many cards from the top of the payer's library.
    MoveLibraryTop {
        count: u16,
        destination: vizier_content_magic::LibraryTopDestination,
    },
    /// Remove this many counters from permanents the payer controls. The
    /// payer chooses the permanent and the kind of each counter.
    RemoveAnyCounters {
        predicate: TargetSpecPredicate,
        count: u16,
    },
    /// Alternatives chosen as the cost is determined (CR 601.2b). A chosen
    /// permanent pays `permanent`, a chosen card from hand pays `discard`,
    /// and no choice pays `otherwise`.
    Alternatives {
        permanent: Option<PermanentAlternativeSpec>,
        discard: Option<DiscardAlternativeSpec>,
        otherwise: Option<ObjectlessAlternativeSpec>,
    },
    SacrificeAttachedCreature,
    TapAttachedPermanent,
    ExertSource,
    TapPermanentCount {
        count: u16,
        predicate: TargetSpecPredicate,
    },
    UntapPermanentCount {
        count: u16,
        predicate: TargetSpecPredicate,
    },
    TapCreaturesTotalPower {
        minimum_power: u16,
        exclude_source: bool,
    },
    DiscardLastCardDrawnThisTurn,
    DiscardRandomCards(u16),
    DiscardCard {
        color: ManaColor,
        nonmatching: bool,
    },
    /// Exile one card from the payer's hand (rule 118.9): of `color`, and
    /// with mana value X where `mana_value_x` states it.
    ExileCardFromHand {
        color: Option<ManaColor>,
        mana_value_x: bool,
    },
    RevealCardsFromHand {
        card: vizier_content_magic::RevealedCard,
        count: u16,
    },
}

/// What a chosen permanent pays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermanentAlternativeSpec {
    Sacrifice(TargetSpecPredicate),
    Tap(TargetSpecPredicate),
    Blight(u16),
}

/// What a chosen card from hand pays. `None` admits any card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscardAlternativeSpec {
    pub object: Option<crate::ability_spec::SelectionPredicateSpec>,
}

/// The alternative that takes no object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectlessAlternativeSpec {
    Mana(crate::ManaCostExpr),
    Life(u16),
}

/// Common one-object and life costs with Magic's selection and expression leaves.
pub type AdditionalCostSpec = vizier_content_text::cost::AdditionalCostSpec<
    TargetSpecPredicate,
    TargetSpecPredicate,
    TargetSpecPredicate,
    NumberExpr,
    AdditionalCostExtension,
    crate::CounterKind,
>;
