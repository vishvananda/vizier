//! Changes that an effect makes to a spell (rules 601.2f and 611.2), and the
//! description of the spells that receive them.

#![forbid(clippy::wildcard_enum_match_arm)]

use crate::{CounterKind, ObjectPredicate, ProhibitedPlayers, Register};

/// The most changes one effect makes to a spell.
pub const MAXIMUM_SPELL_CHANGES: usize = 8;

/// One change to a spell.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpellChange {
    CantBeCountered,
    /// A rule on controlled spells. Only a countering spell with a named
    /// color is prevented (rules 611.2c and 701.6a).
    CantBeCounteredBySpells {
        colors: u8,
    },
    /// The spell costs less generic mana to cast (rule 601.2f).
    ReduceGeneric(u32),
    /// The spell costs more generic mana to cast (rule 601.2f).
    IncreaseGeneric(u32),
    /// The permanent that the spell becomes enters with additional counters
    /// (rule 614.1c).
    EntersWithCounters {
        kind: CounterKind,
        count: u16,
    },
    /// The spell gains an ability that applies while it is cast or when it
    /// becomes cast (rules 601.2f-i).
    GrantAbility(SpellAbility),
    /// The spell can be cast as though it had flash (rule 601.3b). A static
    /// rule or an effect that waits for the next spell makes this change.
    AsThoughFlash,
    /// The permanent that the spell becomes enters tapped (rule 614.1d).
    EntersTapped,
    /// The spell costs less generic mana by the number that the last input of
    /// the operation holds as the effect is created (rules 608.2h and
    /// 601.2f).
    ReduceGenericRead,
    /// A spell that is cast for this keyword cost costs more or less generic
    /// mana (rule 601.2f). Only a static rule makes this change.
    KeywordCost {
        cast: KeywordCast,
        increase: bool,
        amount: u32,
    },
    /// The permanent that the spell becomes enters with as many counters as
    /// the last input of the operation holds when the effect is created
    /// (rules 608.2h and 614.1c). Only the change of a spell itself has it.
    EntersWithCountersRead {
        kind: CounterKind,
    },
    /// The resolved spell goes elsewhere instead of its owner's graveyard
    /// (rules 608.2m and 614.6).
    ResolvesInstead(ResolveInstead),
    /// The caster may pay the announced spell's mana value in life instead
    /// of its mana cost (rules 118.9 and 601.2b).
    OfferLifeByManaValue,
}

/// Where a resolved spell goes instead of the graveyard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResolveInstead {
    /// Exile, and the card becomes plotted (rule 702.170c).
    Plotted,
    /// Exile with this many time counters, and the card gains suspend if it
    /// does not have it (rule 702.62).
    Suspended(u16),
    /// The owner's hand (Soulfire Grand Master).
    Hand,
    /// Exile. The card goes on the record of the source of the change
    /// (rule 607.2a).
    Exiled,
}

/// The keyword cost that a spell is cast for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeywordCast {
    /// Rule 702.34.
    Flashback,
    /// Rule 702.109.
    Dash,
    /// Rule 702.27.
    Buyback,
}

impl KeywordCast {
    /// The tag in hashes and on the wire.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Flashback => 1,
            Self::Dash => 2,
            Self::Buyback => 3,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Flashback),
            2 => Some(Self::Dash),
            3 => Some(Self::Buyback),
            _ => None,
        }
    }
}

/// An ability that a waiting effect gives to the next spell.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpellAbility {
    /// Rule 702.51.
    Convoke,
    /// Rule 702.126.
    Improvise,
    /// Rule 702.125.
    Undaunted,
    /// Rule 702.41.
    Affinity(SpellAffinity),
    /// Rule 702.85.
    Cascade,
    /// Rule 702.40.
    Storm,
    /// Rule 702.66.
    Delve,
    /// Rule 702.56. The linked trigger states the cost.
    Replicate,
    /// Rule 702.119, with the mana cost of the spell as the emerge cost.
    Emerge,
    /// Rule 702.144a. The linked trigger makes the copies.
    Demonstrate,
    /// Rule 702.60a. The linked trigger states how many cards it reveals.
    Ripple,
    /// Rule 702.88a. The linked ability casts the card from exile.
    Rebound,
    /// Rule 702.153a, with the least power of the sacrificed creature. The
    /// linked trigger makes the copy.
    Casualty(u16),
    /// Rule 702.76. Fixed symbol counts in generic, W, U, B, R, G, C order.
    Prowl([u8; 7]),
    /// Rule 702.173. Same fixed mana vocabulary as prowl.
    Freerunning([u8; 7]),
}

/// The permanents that an affinity counts.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpellAffinity {
    /// The runtime bit of one permanent type.
    PermanentType(u8),
    Subtype(String),
    Tokens,
}

impl SpellAbility {
    /// The tag in hashes and on the wire.
    #[must_use]
    pub const fn tag(&self) -> u8 {
        match self {
            Self::Convoke => 1,
            Self::Improvise => 2,
            Self::Undaunted => 3,
            Self::Affinity(_) => 4,
            Self::Cascade => 5,
            Self::Storm => 6,
            Self::Delve => 7,
            Self::Replicate => 8,
            Self::Emerge => 9,
            Self::Demonstrate => 10,
            Self::Ripple => 11,
            Self::Rebound => 12,
            Self::Casualty(_) => 32,
            Self::Prowl(_) => 33,
            Self::Freerunning(_) => 34,
        }
    }

    /// Whether the ability is a triggered ability of the spell, which the
    /// effect links to the ability that declares it.
    #[must_use]
    pub const fn triggers(&self) -> bool {
        match self {
            Self::Cascade
            | Self::Storm
            | Self::Replicate
            | Self::Demonstrate
            | Self::Ripple
            | Self::Rebound
            | Self::Casualty(_) => true,
            Self::Convoke
            | Self::Improvise
            | Self::Undaunted
            | Self::Affinity(_)
            | Self::Delve
            | Self::Prowl(_)
            | Self::Freerunning(_)
            | Self::Emerge => false,
        }
    }
}

impl SpellAffinity {
    /// The tag in hashes and on the wire.
    #[must_use]
    pub const fn tag(&self) -> u8 {
        match self {
            Self::PermanentType(_) => 1,
            Self::Subtype(_) => 2,
            Self::Tokens => 3,
        }
    }
}

impl SpellChange {
    /// The tag in hashes and on the wire.
    #[must_use]
    pub const fn tag(&self) -> u8 {
        match self {
            Self::CantBeCountered => 1,
            Self::ReduceGeneric(_) => 2,
            Self::IncreaseGeneric(_) => 3,
            Self::EntersWithCounters { .. } => 4,
            Self::GrantAbility(_) => 5,
            Self::AsThoughFlash => 6,
            Self::EntersTapped => 7,
            Self::ReduceGenericRead => 8,
            Self::KeywordCost { .. } => 9,
            Self::EntersWithCountersRead { .. } => 10,
            Self::ResolvesInstead(_) => 11,
            Self::CantBeCounteredBySpells { .. } => 12,
            Self::OfferLifeByManaValue => 13,
        }
    }

    /// Whether the change applies as the spell is cast, so it can only be
    /// part of an effect that waits for the next spell.
    #[must_use]
    pub const fn applies_as_cast(&self) -> bool {
        match self {
            Self::ReduceGeneric(_)
            | Self::IncreaseGeneric(_)
            | Self::ReduceGenericRead
            | Self::GrantAbility(_)
            | Self::AsThoughFlash
            | Self::OfferLifeByManaValue
            | Self::KeywordCost { .. } => true,
            Self::CantBeCounteredBySpells { .. }
            | Self::CantBeCountered
            | Self::EntersWithCounters { .. }
            | Self::EntersWithCountersRead { .. }
            | Self::EntersTapped
            | Self::ResolvesInstead(_) => false,
        }
    }

    /// Whether the change can only apply before the spell is cast. A spell
    /// reads a rebound as it resolves (rule 702.88a), so a spell that is
    /// cast already can gain one.
    #[must_use]
    pub const fn needs_a_later_cast(&self) -> bool {
        self.applies_as_cast() && !matches!(self, Self::GrantAbility(SpellAbility::Rebound))
    }

    /// Whether the change gives the spell a triggered ability.
    #[must_use]
    pub const fn grants_trigger(&self) -> bool {
        match self {
            Self::GrantAbility(ability) => ability.triggers(),
            Self::CantBeCounteredBySpells { .. }
            | Self::CantBeCountered
            | Self::ReduceGeneric(_)
            | Self::IncreaseGeneric(_)
            | Self::EntersWithCounters { .. }
            | Self::AsThoughFlash
            | Self::OfferLifeByManaValue
            | Self::EntersTapped
            | Self::ReduceGenericRead
            | Self::KeywordCost { .. }
            | Self::EntersWithCountersRead { .. }
            | Self::ResolvesInstead(_) => false,
        }
    }

    /// Whether a static rule of a permanent can make this change to each
    /// spell that it describes. The engine reads each of these from the live
    /// rules: the permission to cast, the payment, a counter request or the
    /// triggers of the cast spell.
    #[must_use]
    pub const fn stands(&self) -> bool {
        match self {
            Self::AsThoughFlash | Self::CantBeCountered | Self::KeywordCost { .. } => true,
            Self::GrantAbility(ability) => match ability {
                SpellAbility::Convoke
                | SpellAbility::Improvise
                | SpellAbility::Delve
                | SpellAbility::Undaunted
                | SpellAbility::Affinity(_)
                // The static ability links the trigger that the spell gains.
                | SpellAbility::Cascade
                | SpellAbility::Storm
                | SpellAbility::Demonstrate
                | SpellAbility::Ripple
                // The resolution of the spell reads the rule.
                | SpellAbility::Rebound
                // The casting elections read the rule.
                | SpellAbility::Replicate
                | SpellAbility::Casualty(_)
                | SpellAbility::Prowl(_)
                | SpellAbility::Freerunning(_)
                | SpellAbility::Emerge => true,
            },
            Self::CantBeCounteredBySpells { .. }
            | Self::OfferLifeByManaValue
            | Self::ReduceGeneric(_)
            | Self::IncreaseGeneric(_)
            | Self::ReduceGenericRead
            | Self::EntersWithCounters { .. }
            | Self::EntersWithCountersRead { .. }
            | Self::EntersTapped
            | Self::ResolvesInstead(_) => false,
        }
    }

    /// Whether the change names a positive quantity and no empty name.
    #[must_use]
    pub fn is_positive(&self) -> bool {
        match self {
            Self::CantBeCountered
            | Self::AsThoughFlash
            | Self::OfferLifeByManaValue
            | Self::EntersTapped
            | Self::ReduceGenericRead
            | Self::EntersWithCountersRead { .. }
            | Self::ResolvesInstead(
                ResolveInstead::Plotted | ResolveInstead::Hand | ResolveInstead::Exiled,
            ) => true,
            Self::CantBeCounteredBySpells { colors } => (1..=31).contains(colors),
            Self::ResolvesInstead(ResolveInstead::Suspended(counters)) => *counters > 0,
            Self::ReduceGeneric(amount)
            | Self::IncreaseGeneric(amount)
            | Self::KeywordCost { amount, .. } => *amount > 0,
            Self::EntersWithCounters { count, .. } => *count > 0,
            Self::GrantAbility(ability) => match ability {
                SpellAbility::Affinity(SpellAffinity::PermanentType(bit)) => bit.is_power_of_two(),
                SpellAbility::Affinity(SpellAffinity::Subtype(name)) => !name.is_empty(),
                SpellAbility::Affinity(SpellAffinity::Tokens)
                | SpellAbility::Convoke
                | SpellAbility::Improvise
                | SpellAbility::Undaunted
                | SpellAbility::Cascade
                | SpellAbility::Storm
                | SpellAbility::Delve
                | SpellAbility::Replicate
                | SpellAbility::Prowl(_)
                | SpellAbility::Freerunning(_)
                | SpellAbility::Emerge
                | SpellAbility::Demonstrate
                | SpellAbility::Ripple
                | SpellAbility::Rebound => true,
                SpellAbility::Casualty(power) => *power > 0,
            },
        }
    }
}

impl SpellChange {
    /// Whether the change reads the number that the last input holds.
    #[must_use]
    pub const fn reads_number(&self) -> bool {
        matches!(
            self,
            Self::ReduceGenericRead | Self::EntersWithCountersRead { .. }
        )
    }
}

/// The inputs of `ChangeSpell` in their parts: the subject, the subtype words
/// that the predicate reads, and the number that a change reads.
#[must_use]
pub fn spell_change_operands<'a>(
    inputs: &'a [Register],
    changes: &[SpellChange],
) -> Option<(Register, &'a [Register], Option<Register>)> {
    let (subject, rest) = inputs.split_first()?;
    if changes.iter().any(SpellChange::reads_number) {
        let (amount, words) = rest.split_last()?;
        Some((*subject, words, Some(*amount)))
    } else {
        Some((*subject, rest, None))
    }
}

/// The spell that a waiting effect changes: the first one that the player
/// casts and that satisfies this description. `predicate` reads the subtype
/// words that follow the subject in the operation's inputs.
///
/// With `standing`, the description is of a static rule: it changes each such
/// spell of the players that it names, while the rule applies. Its inputs
/// have no subject, and at most the source follows the words.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NextSpell {
    pub predicate: Option<ObjectPredicate>,
    /// The effect ends with the turn (rule 514.2).
    pub this_turn: bool,
    pub standing: Option<StandingSpells>,
    /// "The next spell you cast from your hand": the zone of the awaited
    /// cast. A static rule names its zone in `standing`.
    pub origin: Option<CastOrigin>,
}

impl NextSpell {
    /// A linked trigger collected at cast completion, after payment. These
    /// rules can test facts that are not known during cost determination.
    #[must_use]
    pub fn first_cast_trigger(&self, changes: &[SpellChange]) -> bool {
        !self.this_turn
            && self.origin.is_none()
            && matches!(
                self.standing,
                Some(StandingSpells {
                    players: ProhibitedPlayers::Controller,
                    frequency: SpellFrequency::FirstEachTurn,
                    span: StandingSpan::Static,
                    ..
                })
            )
            && matches!(
                changes,
                [SpellChange::GrantAbility(
                    SpellAbility::Cascade
                        | SpellAbility::Demonstrate
                        | SpellAbility::Storm
                        | SpellAbility::Ripple
                )]
            )
    }

    /// The single subtype word is checked when decoding the static rule.
    #[must_use]
    pub fn first_paid_cast(&self, changes: &[SpellChange]) -> bool {
        self.first_cast_trigger(changes)
            && self.standing.is_some_and(|rule| rule.origin.is_none())
            && matches!(&self.predicate, Some(ObjectPredicate::ManaSpentFrom {
                activation: false, source
            }) if **source == ObjectPredicate::Subtype(0))
    }
}

/// Whose spells a rule changes, which of them and for how long.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StandingSpells {
    pub players: ProhibitedPlayers,
    pub frequency: SpellFrequency,
    /// The zone that the spell is cast from. `None` is each zone.
    pub origin: Option<CastOrigin>,
    pub span: StandingSpan,
}

/// How long a rule about spells holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StandingSpan {
    /// While the permanent whose static ability states it applies it.
    Static,
    /// A resolving effect's rule that ends with the turn (rule 514.2).
    ThisTurn,
    /// A resolving effect's rule that ends as the next turn of its
    /// controller begins (rule 611.2a).
    UntilYourNextTurn,
}

impl StandingSpan {
    /// The tag of a rule with this span, in hashes and on the wire. The
    /// tags below 2 mark a change of the next spell.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Static => 2,
            Self::ThisTurn => 3,
            Self::UntilYourNextTurn => 4,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            2 => Some(Self::Static),
            3 => Some(Self::ThisTurn),
            4 => Some(Self::UntilYourNextTurn),
            _ => None,
        }
    }
}

/// A zone that a player casts a spell from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CastOrigin {
    /// The hand of the caster.
    Hand,
    Exile,
    /// Any zone except this caster's hand, including another player's hand.
    OutsideHand,
    /// The graveyard of the caster.
    Graveyard,
}

impl CastOrigin {
    /// The tag in hashes and on the wire. Zero is each zone.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Hand => 1,
            Self::Exile => 2,
            Self::Graveyard => 3,
            Self::OutsideHand => 4,
        }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Hand),
            2 => Some(Self::Exile),
            3 => Some(Self::Graveyard),
            4 => Some(Self::OutsideHand),
            _ => None,
        }
    }
}

/// Which of the spells that a static rule describes it changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpellFrequency {
    Every,
    /// The first such spell that its caster casts in a turn.
    FirstEachTurn,
    /// Each such spell that the player controls, also a copy that was not
    /// cast (rule 707.10).
    EveryControlled,
}

impl SpellFrequency {
    /// The tag in hashes and on the wire.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Every => 1,
            Self::FirstEachTurn => 2,
            Self::EveryControlled => 3,
        }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Every),
            2 => Some(Self::FirstEachTurn),
            3 => Some(Self::EveryControlled),
            _ => None,
        }
    }
}
