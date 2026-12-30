//! Typed additional payment costs shared by casting and activation.
use super::{CardTypeId, ManaColor, NumberExpr, PermanentType, SubtypeId, TargetPredicate};

/// How many times a counted cost takes its one object or counter. The payer
/// announces the number as X (rules 107.3a and 601.2b), so one decision, one
/// payment and one record serve every amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostAmount {
    /// The X that the text prints.
    ChosenX,
    /// Every object that the cost accepts, or every counter.
    All,
    /// Half the payer's life total, rounded up.
    HalfLife,
    /// The payer chooses at least `least` and at most `most`.
    Chosen { least: u16, most: Option<u16> },
    /// "You may": the payer takes the part as printed once, or not at all.
    Optional,
    /// Any number, beside an {X} of the mana cost. X already states that
    /// value, so the payer announces this number as Y (rule 601.2b). A spell
    /// cast without the announcement takes none.
    AnyNumberBesideX,
}

/// What a behold cost shows: a permanent that the payer controls, or one card
/// elsewhere (rule 701.4a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeholdQuality<S = SubtypeId> {
    /// A permanent of this subtype, or a card of it from hand.
    Subtype(S),
    /// "Choose a creature you control or reveal a creature card from your
    /// hand."
    Creature,
    /// "Choose a creature you control or a warped creature card you own in
    /// exile."
    CreatureOrWarped,
}

/// Where a library-top cost puts its cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryTopDestination {
    Exile,
    /// Mill.
    Graveyard,
}

/// The cards that a reveal cost takes from a hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevealedCard {
    Color(ManaColor),
    Creature,
    ColorlessCreature,
    Artifact,
    /// A card with {X} in its mana cost.
    ManaCostWithX,
    /// A creature card with at least this power.
    CreaturePowerAtLeast(u8),
    /// "Reveal two cards from your hand": each card of the hand.
    Any,
}

impl RevealedCard {
    /// The byte that the hashes and the catalog write. A color keeps its mana
    /// color byte.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Color(ManaColor::White) => 1,
            Self::Color(ManaColor::Blue) => 2,
            Self::Color(ManaColor::Black) => 3,
            Self::Color(ManaColor::Red) => 4,
            Self::Color(ManaColor::Green) => 5,
            Self::Color(ManaColor::Colorless) => 6,
            Self::Creature => 100,
            Self::ColorlessCreature => 101,
            Self::Artifact => 102,
            Self::ManaCostWithX => 103,
            Self::Any => 104,
            Self::CreaturePowerAtLeast(power) => 128 | (power & 127),
        }
    }

    /// The kind that `tag` names. A cost of a color names one of the five
    /// colors.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        Some(match tag {
            1 => Self::Color(ManaColor::White),
            2 => Self::Color(ManaColor::Blue),
            3 => Self::Color(ManaColor::Black),
            4 => Self::Color(ManaColor::Red),
            5 => Self::Color(ManaColor::Green),
            100 => Self::Creature,
            101 => Self::ColorlessCreature,
            102 => Self::Artifact,
            103 => Self::ManaCostWithX,
            104 => Self::Any,
            128..=255 => Self::CreaturePowerAtLeast(tag - 128),
            _ => return None,
        })
    }
}

#[allow(
    clippy::large_enum_variant,
    reason = "Additional costs keep their existing inline target predicate representation"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdditionalCostDefinition {
    /// `each` with its number fixed by `amount`. The announced number
    /// replaces the printed count before anything is paid; see
    /// `AdditionalCostDefinition::counted`.
    Counted {
        each: Box<AdditionalCostDefinition>,
        amount: CostAmount,
        /// The generic mana that each one takes off the total cost
        /// (rule 601.2f).
        reduces: u16,
    },
    /// Move this many cards from the top of the payer's library (rules 118.3
    /// and 701.17b). The payer chooses nothing.
    MoveLibraryTop {
        count: u16,
        destination: LibraryTopDestination,
    },
    /// CR 701.59 mandatory graveyard payment, evaluated after choosing targets.
    CollectEvidence(crate::EvidenceRequirement),
    /// Mandatory generic mana cost with artifact and creature tapping assistance (CR 701.67).
    Waterbend(u16),
    /// Pay counters from the activating player.
    PayPlayerCounters {
        counter: crate::CounterKind,
        count: u16,
    },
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
        quality: BeholdQuality,
        or_pay: Option<u16>,
        grants_flash: bool,
        /// Only a card revealed from hand is a witness.
        hand_only: bool,
        /// "Behold a Kithkin and exile it": the witness moves to exile, on
        /// the record of the spell (rules 607.2a and 701.4a).
        exiled: bool,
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
    /// Exile cards from the hand: each of `color`, and with mana value X
    /// where `mana_value_x` states it.
    ExileCardFromHand {
        color: Option<ManaColor>,
        mana_value_x: bool,
        /// One for a printed card. A counted cost puts its announced number
        /// here before anything is paid.
        count: u16,
    },
    /// Reveal `count` cards of one kind from the hand; they stay there
    /// (rule 701.20a).
    RevealCardsFromHand {
        card: RevealedCard,
        count: u16,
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
    /// "Blight X": the announced X is the number of counters (rule 107.3a).
    BlightX,
    /// Discard the entire hand as one cost, including an empty hand.
    DiscardHand,
    /// Each other player gains this much life. Where one of them cannot gain
    /// life, the cost cannot be paid (rule 119.7).
    EachOtherPlayerGainsLife(u16),
    DiscardChosenCard,
    /// Put one card from the hand on top of the library of its owner
    /// (rules 118.3 and 401.4).
    PutHandCardOnLibraryTop,
    DiscardPermanentsOfType {
        count: u16,
        permanent_type: PermanentType,
    },
    SacrificeTokenSubtype(SubtypeId),
    /// Alternatives chosen as the cost is determined (CR 601.2b). A chosen
    /// permanent pays `permanent`, a chosen card from hand pays `discard`,
    /// and no choice pays `otherwise`. At most one of each, so the chosen
    /// object states which alternative was chosen.
    Alternatives {
        permanent: Option<PermanentAlternative>,
        discard: Option<DiscardAlternative>,
        otherwise: Option<ObjectlessAlternative>,
    },
    /// Discard this many cards from hand that the object predicate accepts.
    DiscardMatching {
        count: u16,
        object: super::SelectionPredicateDefinition,
    },
    /// Remove exactly this many counters of one kind from permanents the
    /// payer controls and chooses (CR 601.2h). A permanent chosen twice
    /// loses two.
    RemoveCountersExact {
        predicate: TargetPredicate,
        counter: crate::CounterKind,
        count: u16,
    },
    /// Remove exactly this many counters from permanents that the payer
    /// controls and the predicate accepts. The payer names the permanent
    /// and the kind of each counter as the cost is paid (CR 601.2h).
    RemoveAnyCounters {
        predicate: TargetPredicate,
        count: u16,
    },
    TapAttachedPermanent,
    ExertSource,
    ExileXCardsFromYourGraveyard,
    /// Discard the announced X cards (CR 107.3a). `None` admits any card.
    DiscardXCards(Option<PermanentType>),
    ExileCardsFromYourGraveyard {
        count: u16,
        /// A card must have at least one of these types. Empty admits any card.
        card_types: Vec<CardTypeId>,
        exclude_source: bool,
    },
    ExileCardsFromSingleGraveyard {
        count: u16,
        card_types: Vec<CardTypeId>,
    },
    /// Exile the current top card of the activating player's graveyard.
    ExileTopCardOfYourGraveyard,
    /// Exile the card of this type that is nearest the top of the payer's
    /// graveyard (rules 118.3 and 404.2).
    ExileTopTypedCardOfYourGraveyard(CardTypeId),
    /// Exile exactly `count` cards of `color` nearest the top of the payer's
    /// graveyard, skipping other cards without a choice. `count` is positive
    /// and `color` is one of the five colors. Exclude the source when stated.
    ExileTopColoredCardsFromYourGraveyard {
        count: u16,
        color: ManaColor,
        exclude_source: bool,
    },
    /// Put cards from the payer's graveyard on the bottom of the payer's
    /// library (rules 118.3 and 401.4): `count` cards that the payer chooses,
    /// or with `source` the card that has this ability.
    GraveyardCardsToLibraryBottom {
        count: u16,
        source: bool,
    },
    /// Sacrifice the object that granted this ability (rules 113.7a and
    /// 701.21a).
    SacrificeGrantingObject,
    /// Unattach the object that granted this ability from the object that has
    /// it (rule 701.3d).
    UnattachGrantingObject,
    /// Tap the object that granted the ability, whoever controls it (rules
    /// 118.1 and 701.26a).
    TapGrantingObject,
    /// Exile the object that granted the ability, whoever controls it
    /// (rules 118.1 and 701.13a).
    ExileGrantingObject,
    /// Put one card that an opponent owns from exile into that player's
    /// graveyard (rules 118.3 and 601.2h).
    PutOpponentExiledCardIntoGraveyard,
    /// "Put a card exiled with this into its owner's graveyard", a creature
    /// card when `creature` (rules 118.3 and 607.2a).
    PutExiledWithSourceIntoGraveyard {
        creature: bool,
    },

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

impl AdditionalCostDefinition {
    /// The cost that takes `count` objects or counters of this one-unit form.
    /// `None` for a form that states no count. A counted cost is never zero:
    /// a caller drops the part instead.
    #[must_use]
    pub fn with_count(&self, count: u16) -> Option<Self> {
        let mut cost = self.clone();
        match &mut cost {
            Self::SacrificePermanents { count: held, .. }
            | Self::TapPermanentCount { count: held, .. }
            | Self::UntapPermanentCount { count: held, .. }
            | Self::ExileCardsFromYourGraveyard { count: held, .. }
            | Self::DiscardMatching { count: held, .. }
            | Self::ExileCardFromHand { count: held, .. }
            | Self::RevealCardsFromHand { count: held, .. }
            | Self::RemoveCountersExact { count: held, .. }
            | Self::PayPlayerCounters { count: held, .. }
            | Self::DiscardRandomCards(held)
            | Self::Waterbend(held) => *held = count,
            Self::ReturnPermanentsToHand { count: held, .. }
            | Self::RemoveSourceCounters { count: held, .. } => {
                *held = NumberExpr::Constant(i64::from(count));
            }
            Self::PayLife(held) => *held = NumberExpr::Constant(i64::from(count)),
            Self::Counted { .. }
            | Self::PutHandCardOnLibraryTop
            | Self::MoveLibraryTop { .. }
            | Self::CollectEvidence(_)
            | Self::Flash(_)
            | Self::RemoveCounters { .. }
            | Self::PutSourceCounters { .. }
            | Self::Behold { .. }
            | Self::CraftMaterials(_)
            | Self::ForecastReveal { .. }
            | Self::RevealSourceReturnUnblockedAttacker
            | Self::ReturnUnblockedAttacker
            | Self::SacrificeArtifactEnchantmentOrToken
            | Self::SacrificeCreaturePowerAtLeast(_)
            | Self::SacrificePermanent(_)
            | Self::SacrificeAttachedCreature
            | Self::SacrificePermanentWithManaValue { .. }
            | Self::SacrificePermanentOrPayMana { .. }
            | Self::SacrificePermanentOrPay { .. }
            | Self::ExilePermanent(_)
            | Self::SacrificeAnotherPermanent(_)
            | Self::SacrificeAnyNumber(_)
            | Self::Blight(_)
            | Self::BlightX
            | Self::DiscardHand
            | Self::EachOtherPlayerGainsLife(_)
            | Self::DiscardChosenCard
            | Self::DiscardPermanentsOfType { .. }
            | Self::SacrificeTokenSubtype(_)
            | Self::Alternatives { .. }
            | Self::RemoveAnyCounters { .. }
            | Self::TapAttachedPermanent
            | Self::ExertSource
            | Self::ExileXCardsFromYourGraveyard
            | Self::DiscardXCards(_)
            | Self::ExileCardsFromSingleGraveyard { .. }
            | Self::ExileTopCardOfYourGraveyard
            | Self::ExileTopTypedCardOfYourGraveyard(_)
            | Self::ExileTopColoredCardsFromYourGraveyard { .. }
            | Self::GraveyardCardsToLibraryBottom { .. }
            | Self::SacrificeGrantingObject
            | Self::UnattachGrantingObject
            | Self::TapGrantingObject
            | Self::ExileGrantingObject
            | Self::PutOpponentExiledCardIntoGraveyard
            | Self::PutExiledWithSourceIntoGraveyard { .. }
            | Self::TapPermanent(_)
            | Self::TapCreaturesTotalPower { .. }
            | Self::DiscardLastCardDrawnThisTurn
            | Self::GainLife { .. }
            | Self::DiscardCard { .. } => return None,
        }
        Some(cost)
    }
}

/// What a chosen permanent pays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermanentAlternative {
    Sacrifice(TargetPredicate),
    Tap(TargetPredicate),
    Blight(u16),
}

/// What a chosen card from hand pays. `None` admits any card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscardAlternative {
    pub object: Option<super::SelectionPredicateDefinition>,
}

/// The alternative that takes no object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectlessAlternative {
    Mana(crate::ManaCostExpr),
    Life(u16),
}
