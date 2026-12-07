use super::TargetSpecPredicate;
use crate::{ManaColor, NumberExpr};

#[allow(
    clippy::large_enum_variant,
    reason = "Compound costs keep their existing inline target predicate representation"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdditionalCostExtension {
    CollectEvidence(vizier_content_magic::EvidenceRequirement),
    /// Mandatory generic mana cost with artifact and creature tapping assistance (CR 701.67).
    Waterbend(u16),
    /// Optional additional mana granting flash for this casting only.
    Flash(crate::ManaCostExpr),
    /// CR 701.59: exile a graveyard subset whose total mana value reaches the threshold.
    /// CR 701.4 witness, optional mana alternative and conditional flash.
    Behold {
        subtype: String,
        or_pay: Option<u16>,
        grants_flash: bool,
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
    ExileCardsFromYourGraveyard {
        count: u16,
    },
    ExileCardsFromSingleGraveyard {
        count: u16,
        permanent_types: Vec<crate::PermanentType>,
    },
    ExileTopCardOfYourGraveyard,
    /// Put this many -1/-1 counters on one creature the payer controls (CR 701.68).
    Blight(u16),
    DiscardChosenCard,
    DiscardPermanentsOfType {
        count: u16,
        permanent_type: crate::PermanentType,
    },
    SacrificeTokenSubtype(String),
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
