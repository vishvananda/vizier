//! A spending predicate of restricted mana as literals in disjunctive normal
//! form, and the riders that the mana puts on what it pays for (CR 106.6).
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    CardTypeId, MAXIMUM_MANA_SPEND_RESTRICTIONS, ManaColor, ManaSpendFact, ManaSpendQuality,
    ManaSpendQualitySpec, ManaSpendRestrictionDefinition, ManaSpendRestrictionSpec, RegionCardType,
    SemanticRegistries,
};

/// The most riders one mana ability puts on its units.
pub const MAXIMUM_MANA_SPEND_RIDERS: usize = 2;

/// What a payment is, one bit each.
pub struct ManaPayments;

impl ManaPayments {
    pub const CAST: u8 = 1;
    /// An ability whose source is a permanent.
    pub const ACTIVATE_PERMANENT: u8 = 1 << 1;
    /// An ability whose source is not a permanent.
    pub const ACTIVATE_ELSEWHERE: u8 = 1 << 2;
    pub const ACTIVATE: u8 = Self::ACTIVATE_PERMANENT | Self::ACTIVATE_ELSEWHERE;
    pub const CUMULATIVE_UPKEEP: u8 = 1 << 3;
    pub const UNLOCK_DOOR: u8 = 1 << 4;
    pub const TURN_FACE_UP: u8 = 1 << 5;
    pub const FORETELL: u8 = 1 << 6;
    pub const OTHER: u8 = 1 << 7;
    /// Every payment that casts no spell.
    pub const NOT_CAST: u8 = !Self::CAST;
    pub const ALL: u8 = u8::MAX;
}

/// A fact about one payment that is no quality of the object paid for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManaSpendSubjectFact {
    /// The spell is cast face down (CR 708.4).
    FaceDown,
    /// The player who pays owns the spell.
    Owned,
    CastFromHand,
    CastFromGraveyard,
    CastFromExile,
    Devoid,
    Flashback,
    Freerunning,
    /// The spell is cast for its disturb cost (CR 702.146).
    Disturb,
    /// The permanent turned face up was manifested (CR 701.34).
    Manifested,
    /// The cost paid to turn it face up is a morph cost (CR 702.37e).
    MorphCost,
    /// The ability paid for is a power-up ability.
    PowerUp,
    /// The ability paid for is an equip ability (CR 702.6).
    Equip,
    /// The cost paid contains {X} (CR 107.3).
    CostHasX,
    /// The cost paid contains {C} (CR 107.4c).
    CostHasColorless,
    /// The spell cast is kicked (CR 702.33d).
    Kicked,
}

impl ManaSpendSubjectFact {
    /// The stable codec, hash and state tag.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::FaceDown => 1,
            Self::Owned => 2,
            Self::CastFromHand => 3,
            Self::CastFromGraveyard => 4,
            Self::CastFromExile => 5,
            Self::Devoid => 6,
            Self::Flashback => 7,
            Self::Freerunning => 8,
            Self::Disturb => 9,
            Self::Manifested => 10,
            Self::MorphCost => 11,
            Self::PowerUp => 12,
            Self::Equip => 13,
            Self::CostHasX => 14,
            Self::CostHasColorless => 15,
            Self::Kicked => 16,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::FaceDown),
            2 => Some(Self::Owned),
            3 => Some(Self::CastFromHand),
            4 => Some(Self::CastFromGraveyard),
            5 => Some(Self::CastFromExile),
            6 => Some(Self::Devoid),
            7 => Some(Self::Flashback),
            8 => Some(Self::Freerunning),
            9 => Some(Self::Disturb),
            10 => Some(Self::Manifested),
            11 => Some(Self::MorphCost),
            12 => Some(Self::PowerUp),
            13 => Some(Self::Equip),
            14 => Some(Self::CostHasX),
            15 => Some(Self::CostHasColorless),
            16 => Some(Self::Kicked),
            _ => None,
        }
    }

    /// The payments that can answer the fact.
    #[must_use]
    pub const fn payments(self) -> u8 {
        match self {
            Self::FaceDown
            | Self::Owned
            | Self::CastFromHand
            | Self::CastFromGraveyard
            | Self::CastFromExile
            | Self::Devoid
            | Self::Flashback
            | Self::Freerunning
            | Self::Disturb
            | Self::Kicked => ManaPayments::CAST,
            Self::CostHasX | Self::CostHasColorless => ManaPayments::ALL,
            Self::Manifested | Self::MorphCost => ManaPayments::TURN_FACE_UP,
            Self::PowerUp | Self::Equip => ManaPayments::ACTIVATE,
        }
    }
}

/// What one literal tests. `Q` is the source or the catalog quality.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManaSpendAtom<Q> {
    /// `Any` marks a term that only names payments.
    Quality(Q),
    Subject(ManaSpendSubjectFact),
}

/// One literal of one conjunction. A unit with terms can be spent where every
/// term of one group holds: the payment is one of `payments`, and the atom,
/// negated or not, is true of it. An unknown atom is never true.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ManaSpendTerm<Q> {
    pub group: u8,
    pub payments: u8,
    pub negated: bool,
    pub atom: ManaSpendAtom<Q>,
}

/// An atom of one conjunction, negated or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ManaSpendLiteral<Q> {
    pub atom: ManaSpendAtom<Q>,
    pub negated: bool,
}

/// One conjunction: the payments and what must be true of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManaSpendAlternative<Q> {
    pub payments: u8,
    pub literals: Vec<ManaSpendLiteral<Q>>,
}

/// The canonical terms of a disjunction of alternatives. Printed order does not
/// change what the mana can be spent on. Alternatives with the same literals
/// join their payments, and `None` is a repeated payment. `any` is the quality
/// that marks an alternative which only names payments.
#[must_use]
pub fn mana_spend_terms<Q: Copy + Ord>(
    alternatives: Vec<ManaSpendAlternative<Q>>,
    any: Q,
) -> Option<Vec<ManaSpendTerm<Q>>> {
    let mut merged = Vec::<ManaSpendAlternative<Q>>::new();
    for mut alternative in alternatives {
        alternative.literals.sort_unstable();
        alternative.literals.dedup();
        if let Some(same) = merged
            .iter_mut()
            .find(|known| known.literals == alternative.literals)
        {
            if same.payments & alternative.payments != 0 {
                return None;
            }
            same.payments |= alternative.payments;
        } else {
            merged.push(alternative);
        }
    }
    merged.sort_unstable_by(|left, right| {
        (&left.literals, left.payments).cmp(&(&right.literals, right.payments))
    });
    let mut terms = Vec::new();
    for (index, alternative) in merged.into_iter().enumerate() {
        let group = u8::try_from(index).ok()?;
        let payments = alternative.payments;
        let term = |negated, atom| ManaSpendTerm {
            group,
            payments,
            negated,
            atom,
        };
        if alternative.literals.is_empty() {
            terms.push(term(false, ManaSpendAtom::Quality(any)));
        } else {
            terms.extend(
                alternative
                    .literals
                    .into_iter()
                    .map(|literal| term(literal.negated, literal.atom)),
            );
        }
    }
    Some(terms)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManaRiderEffect {
    CantBeCountered,
    EntersWithPlusOneCounter,
    /// The permanent has haste for as long as it stays on the battlefield.
    GainsHaste,
    /// The permanent has haste until the turn ends.
    GainsHasteUntilEndOfTurn,
    /// The ability that made the mana has a linked ability that waits for a
    /// spell that this mana pays for (CR 603.2, 605.1a).
    TriggersAbility,
    /// The commander of the player who cast it enters with a +1/+1 counter for
    /// each time it was cast from the command zone this game (CR 106.6a,
    /// 903.8). Its spell condition is the commander quality.
    CommanderCounterPerCast,
}

impl ManaRiderEffect {
    /// The stable codec, hash and state tag.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::CantBeCountered => 1,
            Self::EntersWithPlusOneCounter => 2,
            Self::GainsHaste => 3,
            Self::GainsHasteUntilEndOfTurn => 4,
            Self::TriggersAbility => 5,
            Self::CommanderCounterPerCast => 6,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::CantBeCountered),
            2 => Some(Self::EntersWithPlusOneCounter),
            3 => Some(Self::GainsHaste),
            4 => Some(Self::GainsHasteUntilEndOfTurn),
            5 => Some(Self::TriggersAbility),
            6 => Some(Self::CommanderCounterPerCast),
            _ => None,
        }
    }
}

/// The spell that a rider asks for: one quality, negated or not, and
/// optionally a card type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ManaRiderSpell<Q, C> {
    pub negated: bool,
    pub quality: Q,
    pub card_type: Option<C>,
}

/// What mana does to the spell it pays for. `spell` is `None` where it is
/// whatever the restriction lets the mana pay for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ManaSpendRider<Q, C> {
    pub effect: ManaRiderEffect,
    pub spell: Option<ManaRiderSpell<Q, C>>,
}

/// The source form of one predicate restriction and its riders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ManaSpendPredicateSpec {
    pub terms: [Option<ManaSpendTerm<ManaSpendQualitySpec>>; MAXIMUM_MANA_SPEND_RESTRICTIONS],
    pub riders:
        [Option<ManaSpendRider<ManaSpendQualitySpec, RegionCardType>>; MAXIMUM_MANA_SPEND_RIDERS],
}

fn quality_words(registries: &SemanticRegistries, quality: ManaSpendQuality) -> Option<String> {
    let lower = |name: &str| name.to_ascii_lowercase();
    Some(match quality {
        ManaSpendQuality::Any => String::new(),
        ManaSpendQuality::CardType(id) => lower(&registries.card_types.get(id)?.external_id),
        ManaSpendQuality::Subtype(id) => lower(&registries.subtypes.get(id)?.external_id),
        ManaSpendQuality::Supertype(id) => lower(&registries.supertypes.get(id)?.external_id),
        ManaSpendQuality::Color(color) => match color {
            ManaColor::White => "white",
            ManaColor::Blue => "blue",
            ManaColor::Black => "black",
            ManaColor::Red => "red",
            ManaColor::Green => "green",
            ManaColor::Colorless => return None,
        }
        .to_owned(),
        ManaSpendQuality::Colorless => "colorless".to_owned(),
        ManaSpendQuality::Multicolored => "multicolored".to_owned(),
        ManaSpendQuality::Fact(fact) => match fact {
            ManaSpendFact::VariableCost => "with X in its mana cost",
            ManaSpendFact::NoAbilities => "with no abilities",
            ManaSpendFact::Commander => "your commander",
            ManaSpendFact::ChosenCreatureType => "of the chosen type",
            ManaSpendFact::ManaValueAtLeast(_) | ManaSpendFact::ExactColorCount(_) => return None,
        }
        .to_owned(),
    })
}

impl ManaSpendTerm<ManaSpendQuality> {
    /// Every identity is in the catalog and the payments can answer the atom.
    #[must_use]
    pub fn is_registered(&self, registries: &SemanticRegistries) -> bool {
        let atom = match self.atom {
            ManaSpendAtom::Quality(quality) => quality.is_registered(registries),
            ManaSpendAtom::Subject(fact) => self.payments & !fact.payments() == 0,
        };
        atom && self.payments != 0 && usize::from(self.group) < MAXIMUM_MANA_SPEND_RESTRICTIONS
    }
}

impl ManaSpendRider<ManaSpendQuality, CardTypeId> {
    #[must_use]
    pub fn is_registered(&self, registries: &SemanticRegistries) -> bool {
        self.spell.is_none_or(|spell| {
            spell.quality.is_registered(registries)
                && spell
                    .card_type
                    .is_none_or(|id| registries.card_types.get(id).is_some())
        })
    }

    /// What the rider does, in words.
    #[must_use]
    pub fn wording(&self, registries: &SemanticRegistries) -> Option<String> {
        let effect = match self.effect {
            ManaRiderEffect::CantBeCountered => "that spell can't be countered",
            ManaRiderEffect::EntersWithPlusOneCounter => {
                "that permanent enters with an additional +1/+1 counter"
            }
            ManaRiderEffect::GainsHaste => "that permanent gains haste",
            ManaRiderEffect::GainsHasteUntilEndOfTurn => {
                "that permanent gains haste until end of turn"
            }
            ManaRiderEffect::TriggersAbility => "an ability of the source of that mana triggers",
            ManaRiderEffect::CommanderCounterPerCast => {
                "your commander enters with a +1/+1 counter for each time it was cast from the command zone"
            }
        };
        let Some(spell) = self.spell else {
            return Some(effect.to_owned());
        };
        let mut words = Vec::new();
        let quality = quality_words(registries, spell.quality)?;
        if !quality.is_empty() {
            words.push(if spell.negated {
                format!("non-{quality}")
            } else {
                quality
            });
        }
        if let Some(kind) = spell.card_type {
            words.push(
                registries
                    .card_types
                    .get(kind)?
                    .external_id
                    .to_ascii_lowercase(),
            );
        }
        words.push("spell".to_owned());
        Some(format!("if spent on a {}, {effect}", words.join(" ")))
    }
}

impl ManaSpendRestrictionSpec {
    /// Terms in canonical order, without riders.
    fn of_terms<const N: usize>(terms: [(u8, ManaSpendQualitySpec); N]) -> Self {
        let mut spec = ManaSpendPredicateSpec {
            terms: [None; MAXIMUM_MANA_SPEND_RESTRICTIONS],
            riders: [None; MAXIMUM_MANA_SPEND_RIDERS],
        };
        for ((group, slot), (payments, quality)) in (0..).zip(&mut spec.terms).zip(terms) {
            *slot = Some(ManaSpendTerm {
                group,
                payments,
                negated: false,
                atom: ManaSpendAtom::Quality(quality),
            });
        }
        Self::Predicate(spec)
    }

    /// "Spend this mana only to cast spells."
    #[must_use]
    pub fn cast_any() -> Self {
        Self::of_terms([(ManaPayments::CAST, ManaSpendQualitySpec::Any)])
    }

    /// "Spend this mana only to cast creature spells."
    #[must_use]
    pub fn cast_card_type(kind: RegionCardType) -> Self {
        Self::of_terms([(ManaPayments::CAST, ManaSpendQualitySpec::CardType(kind))])
    }

    /// "Spend this mana only to activate abilities."
    #[must_use]
    pub fn activate_any() -> Self {
        Self::of_terms([(ManaPayments::ACTIVATE, ManaSpendQualitySpec::Any)])
    }

    /// "Spend this mana only to activate abilities of artifacts."
    #[must_use]
    pub fn activate_permanent_card_type(kind: RegionCardType) -> Self {
        Self::of_terms([(
            ManaPayments::ACTIVATE_PERMANENT,
            ManaSpendQualitySpec::CardType(kind),
        )])
    }

    /// "Spend this mana only to pay cumulative upkeep costs."
    #[must_use]
    pub fn cumulative_upkeep() -> Self {
        Self::of_terms([(ManaPayments::CUMULATIVE_UPKEEP, ManaSpendQualitySpec::Any)])
    }

    /// "This mana can't be spent to cast spells."
    #[must_use]
    pub fn non_spell_costs() -> Self {
        Self::of_terms([(ManaPayments::NOT_CAST, ManaSpendQualitySpec::Any)])
    }

    /// "This mana can't be spent to cast nonartifact spells."
    #[must_use]
    pub fn cast_card_type_or_non_spell_costs(kind: RegionCardType) -> Self {
        Self::of_terms([
            (ManaPayments::NOT_CAST, ManaSpendQualitySpec::Any),
            (ManaPayments::CAST, ManaSpendQualitySpec::CardType(kind)),
        ])
    }
}

impl ManaSpendRestrictionDefinition {
    const fn quality_term(group: u8, payments: u8, quality: ManaSpendQuality) -> Self {
        Self::Term(ManaSpendTerm {
            group,
            payments,
            negated: false,
            atom: ManaSpendAtom::Quality(quality),
        })
    }

    #[must_use]
    pub const fn cast_any() -> Self {
        Self::quality_term(0, ManaPayments::CAST, ManaSpendQuality::Any)
    }

    #[must_use]
    pub const fn cast_card_type(card_type: CardTypeId) -> Self {
        Self::quality_term(0, ManaPayments::CAST, ManaSpendQuality::CardType(card_type))
    }

    #[must_use]
    pub const fn activate_any() -> Self {
        Self::quality_term(0, ManaPayments::ACTIVATE, ManaSpendQuality::Any)
    }

    #[must_use]
    pub const fn activate_permanent_card_type(card_type: CardTypeId) -> Self {
        Self::quality_term(
            0,
            ManaPayments::ACTIVATE_PERMANENT,
            ManaSpendQuality::CardType(card_type),
        )
    }

    #[must_use]
    pub const fn cumulative_upkeep() -> Self {
        Self::quality_term(0, ManaPayments::CUMULATIVE_UPKEEP, ManaSpendQuality::Any)
    }

    #[must_use]
    pub const fn non_spell_costs() -> Self {
        Self::quality_term(0, ManaPayments::NOT_CAST, ManaSpendQuality::Any)
    }

    /// The terms of "can't be spent to cast non-T spells".
    #[must_use]
    pub const fn cast_card_type_or_non_spell_costs(card_type: CardTypeId) -> [Self; 2] {
        [
            Self::non_spell_costs(),
            Self::quality_term(1, ManaPayments::CAST, ManaSpendQuality::CardType(card_type)),
        ]
    }
}
