//! A static replacement of a counted event: counters about to be put, or
//! tokens about to be created (rules 614.1a, 616.1, 122.6 and 111.2), and the
//! integer operands that `ProhibitedAct::ReplaceCount` holds.
//!
//! The rule changes the number of the event, or the tokens that it creates.
//! The shared object predicate describes the permanent that gets counters, or
//! the token that would be created.
#![forbid(clippy::wildcard_enum_match_arm)]

/// The event that a rule replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountEvent {
    Counters,
    Tokens,
    /// The first creation by this player this turn (rule 614.7).
    FirstTokens,
    /// The entry of a described permanent, which then enters with more
    /// counters of one kind (rules 122.6a and 614.1c).
    Entry,
    /// A resolving effect applies to all matching permanents of the first
    /// qualifying entry event, once for that whole group (rule 614.1c).
    NextEntry,
    /// A player would mill cards (rule 701.17a). The players of the rule are
    /// the players who mill.
    Mill,
    /// A player would lose life (rule 119.3). The players of the rule are the
    /// players who lose it.
    LoseLife,
    /// A player would scry (rule 701.22a). The players of the rule are the
    /// players who scry.
    Scry,
    /// A player would proliferate (rule 701.34a). The players of the rule are
    /// the players who proliferate.
    Proliferate,
    /// A modular triggered ability would put counters (rule 702.43a). The
    /// rule names permanents as a rule of counters does.
    ModularCounters,
}

impl CountEvent {
    /// Whether the rule changes a number of counters that would be put.
    #[must_use]
    pub const fn puts_counters(self) -> bool {
        match self {
            Self::Counters | Self::ModularCounters => true,
            Self::Tokens
            | Self::FirstTokens
            | Self::Entry
            | Self::NextEntry
            | Self::Mill
            | Self::LoseLife
            | Self::Scry
            | Self::Proliferate => false,
        }
    }
}

/// What the event becomes. A token of the rule is one that the ability of the
/// rule defines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CountChange {
    /// That many times as many.
    Times(u32),
    /// That many plus a fixed number.
    Plus(u32),
    /// Half that many, rounded down.
    Half,
    /// Counters: not used. Tokens: those tokens plus that many of the rule's
    /// token.
    Also,
    /// Those tokens plus a fixed number of the rule's token.
    AlsoFixed(u32),
    /// That many of the rule's token in place of those tokens. Scry: that
    /// many cards are drawn in place of the scry.
    Instead,
    /// The player may create as many copies of the host. A creature guard
    /// restricts the host in addition to requiring the attachment.
    MayCopyAttached { creature: bool },
    /// During the creator's turn, they may choose a creature other than
    /// the source and replace the entire event with that many copies.
    MayCopyOtherCreature,
    /// In place of each token, one of each of the rule's tokens.
    Each,
    /// Entry: as many counters as the number that the read-only program of
    /// the rule's ability leaves in `register` as the rules are gathered.
    Computed { register: u16 },
    /// Entry: the permanent has these characteristics in addition, for as
    /// long as it stays on the battlefield.
    Becomes(EntryForm),
    /// Entry: one counter of each kind that is on the permanent of the rule.
    KindsOfSource,
}

/// The card types that an entry form names by the bit of each.
pub const ENTRY_FORM_CARD_TYPES: [&str; 7] = [
    "Artifact",
    "Battle",
    "Creature",
    "Enchantment",
    "Kindred",
    "Land",
    "Planeswalker",
];

/// The largest subtype tag that an entry form holds.
pub const MAXIMUM_ENTRY_FORM_SUBTYPE: u16 = (1 << 12) - 1;
/// The largest base power or toughness that an entry form holds.
pub const MAXIMUM_ENTRY_FORM_STAT: u8 = (1 << 6) - 1;

/// "... as a Mutant in addition to its other types", "it becomes a 7/7
/// Dinosaur creature in addition to its other types".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EntryForm {
    /// One bit for each card type of [`ENTRY_FORM_CARD_TYPES`].
    pub card_types: u8,
    /// The characteristic tag of the added subtype, or zero.
    pub subtype: u16,
    /// The base power and base toughness that it sets.
    pub base: Option<(u8, u8)>,
}

impl EntryForm {
    /// Card types in 7 bits, the flag of the base numbers, 6 bits for each of
    /// them and 12 bits for the subtype tag.
    const fn packed(self) -> u32 {
        let (flag, power, toughness) = match self.base {
            Some((power, toughness)) => (1, power as u32, toughness as u32),
            None => (0, 0, 0),
        };
        self.card_types as u32
            | flag << 7
            | power << 8
            | toughness << 14
            | (self.subtype as u32) << 20
    }

    fn unpacked(packed: u32) -> Option<Self> {
        let field = |from: u32, bits: u32| (packed >> from) & ((1 << bits) - 1);
        let base = if field(7, 1) == 1 {
            Some((
                u8::try_from(field(8, 6)).ok()?,
                u8::try_from(field(14, 6)).ok()?,
            ))
        } else {
            None
        };
        let form = Self {
            card_types: u8::try_from(field(0, 7)).ok()?,
            subtype: u16::try_from(field(20, 12)).ok()?,
            base,
        };
        (form.packed() == packed && form.is_valid()).then_some(form)
    }

    #[must_use]
    pub fn is_valid(self) -> bool {
        self.card_types < 1 << ENTRY_FORM_CARD_TYPES.len()
            && self.subtype <= MAXIMUM_ENTRY_FORM_SUBTYPE
            && self.base.is_none_or(|(power, toughness)| {
                power <= MAXIMUM_ENTRY_FORM_STAT && toughness <= MAXIMUM_ENTRY_FORM_STAT
            })
            && (self.card_types != 0 || self.subtype != 0 || self.base.is_some())
    }
}

/// The players of a rule, seen from its controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountPlayers {
    Any,
    You,
    Opponents,
    /// The controller and the teammates.
    Team,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountRule {
    pub event: CountEvent,
    pub change: CountChange,
    /// "An effect would": a cost and a turn-based action do not count.
    pub effect_only: bool,
    /// Who puts the counters, or under whose control the tokens would be.
    pub by: CountPlayers,
    /// The players whose counters the rule changes, when it names players.
    pub players: Option<CountPlayers>,
    /// Whether counters on permanents are changed.
    pub permanents: bool,
    /// The runtime tag of the one counter kind, or every kind.
    pub counter: Option<i64>,
}

/// The largest factor or addend that a rule states.
pub const MAXIMUM_COUNT_RULE_AMOUNT: u32 = 16;

impl CountPlayers {
    const fn tag(self) -> i64 {
        match self {
            Self::Any => 1,
            Self::You => 2,
            Self::Opponents => 3,
            Self::Team => 4,
        }
    }

    const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::Any),
            2 => Some(Self::You),
            3 => Some(Self::Opponents),
            4 => Some(Self::Team),
            _ => None,
        }
    }
}

impl CountRule {
    /// The number of operands that state a rule.
    pub const OPERANDS: usize = 7;

    #[must_use]
    pub fn operands(&self) -> [i64; Self::OPERANDS] {
        let (change, amount) = match self.change {
            CountChange::Times(amount) => (1, amount),
            CountChange::Plus(amount) => (2, amount),
            CountChange::Half => (3, 0),
            CountChange::Also => (4, 0),
            CountChange::AlsoFixed(amount) => (5, amount),
            CountChange::Instead => (6, 0),
            CountChange::Each => (7, 0),
            CountChange::Computed { register } => (8, u32::from(register)),
            CountChange::Becomes(form) => (9, form.packed()),
            CountChange::KindsOfSource => (10, 0),
            CountChange::MayCopyAttached { creature } => (11, u32::from(creature)),
            CountChange::MayCopyOtherCreature => (12, 0),
        };
        let event = match self.event {
            CountEvent::Counters => 1,
            CountEvent::Tokens => 2,
            CountEvent::FirstTokens => 28,
            CountEvent::Entry => 3,
            CountEvent::NextEntry => 27,
            CountEvent::Mill => 4,
            CountEvent::LoseLife => 5,
            CountEvent::Scry => 6,
            CountEvent::Proliferate => 26,
            CountEvent::ModularCounters => 7,
        };
        [
            event * 16 + change,
            i64::from(amount),
            i64::from(self.effect_only),
            self.by.tag(),
            self.players.map_or(0, CountPlayers::tag),
            i64::from(self.permanents),
            self.counter.unwrap_or(-1),
        ]
    }

    /// The rule that `operands` state. Refuses any operand that the rule does
    /// not hold exactly.
    #[must_use]
    pub fn from_operands(operands: &[i64]) -> Option<Self> {
        let [head, amount, effect_only, by, players, permanents, counter] = *operands else {
            return None;
        };
        let event = match head / 16 {
            1 => CountEvent::Counters,
            2 => CountEvent::Tokens,
            28 => CountEvent::FirstTokens,
            3 => CountEvent::Entry,
            27 => CountEvent::NextEntry,
            4 => CountEvent::Mill,
            5 => CountEvent::LoseLife,
            6 => CountEvent::Scry,
            26 => CountEvent::Proliferate,
            7 => CountEvent::ModularCounters,
            _ => return None,
        };
        // A computed change states a register, not an amount.
        let limit = match head % 16 {
            8 => u32::from(u16::MAX),
            9 => u32::MAX,
            _ => MAXIMUM_COUNT_RULE_AMOUNT,
        };
        let amount = u32::try_from(amount)
            .ok()
            .filter(|amount| *amount <= limit)?;
        let change = match (head % 16, amount) {
            (1, 2..) => CountChange::Times(amount),
            (2, 1..) => CountChange::Plus(amount),
            (3, 0) => CountChange::Half,
            (4, 0) => CountChange::Also,
            (5, 1..) => CountChange::AlsoFixed(amount),
            (6, 0) => CountChange::Instead,
            (7, 0) => CountChange::Each,
            (8, register) => CountChange::Computed {
                register: u16::try_from(register).ok()?,
            },
            (9, packed) => CountChange::Becomes(EntryForm::unpacked(packed)?),
            (10, 0) => CountChange::KindsOfSource,
            (11, 0 | 1) => CountChange::MayCopyAttached {
                creature: amount == 1,
            },
            (12, 0) => CountChange::MayCopyOtherCreature,
            _ => return None,
        };
        let rule = Self {
            event,
            change,
            effect_only: match effect_only {
                0 => false,
                1 => true,
                _ => return None,
            },
            by: CountPlayers::from_tag(by)?,
            players: match players {
                0 => None,
                tag => Some(CountPlayers::from_tag(tag)?),
            },
            permanents: match permanents {
                0 => false,
                1 => true,
                _ => return None,
            },
            counter: (counter != -1).then_some(counter),
        };
        rule.is_valid().then_some(rule)
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self.event {
            CountEvent::Counters => {
                matches!(
                    self.change,
                    CountChange::Times(_) | CountChange::Plus(_) | CountChange::Half
                ) && (self.permanents || self.players.is_some())
            }
            CountEvent::ModularCounters => {
                matches!(self.change, CountChange::Plus(_))
                    && self.permanents
                    && self.players.is_none()
                    && self.counter.is_some()
            }
            CountEvent::FirstTokens => {
                matches!(
                    self.change,
                    CountChange::MayCopyAttached { .. } | CountChange::MayCopyOtherCreature
                ) && self.by == CountPlayers::You
                    && self.players.is_none()
                    && !self.permanents
                    && !self.effect_only
                    && self.counter.is_none()
            }
            CountEvent::Tokens => {
                !matches!(
                    self.change,
                    CountChange::Half
                        | CountChange::Computed { .. }
                        | CountChange::Becomes(_)
                        | CountChange::MayCopyAttached { .. }
                        | CountChange::MayCopyOtherCreature
                        | CountChange::KindsOfSource
                ) && self.players.is_none()
                    && !self.permanents
                    && self.counter.is_none()
            }
            CountEvent::NextEntry => {
                matches!(
                    self.change,
                    CountChange::Plus(1..=MAXIMUM_COUNT_RULE_AMOUNT)
                ) && self.permanents
                    && self.players.is_none()
                    && self.by == CountPlayers::Any
                    && self
                        .counter
                        .and_then(crate::CounterKind::from_runtime_tag)
                        .is_some()
                    && !self.effect_only
            }
            CountEvent::Entry => {
                let counters = match self.change {
                    CountChange::Plus(_) | CountChange::Computed { .. } => self.counter.is_some(),
                    CountChange::Becomes(form) => form.is_valid() && self.counter.is_none(),
                    CountChange::KindsOfSource => self.counter.is_none(),
                    CountChange::Times(_)
                    | CountChange::Half
                    | CountChange::Also
                    | CountChange::AlsoFixed(_)
                    | CountChange::Instead
                    | CountChange::MayCopyAttached { .. }
                    | CountChange::MayCopyOtherCreature
                    | CountChange::Each => false,
                };
                counters && self.permanents && self.players.is_none() && !self.effect_only
            }
            CountEvent::Proliferate | CountEvent::LoseLife => {
                matches!(self.change, CountChange::Times(_))
                    && self.players.is_some()
                    && !self.permanents
                    && self.counter.is_none()
                    && !self.effect_only
            }
            CountEvent::Mill => {
                matches!(self.change, CountChange::Times(_) | CountChange::Plus(_))
                    && self.players.is_some()
                    && !self.permanents
                    && self.counter.is_none()
                    && !self.effect_only
            }
            CountEvent::Scry => {
                matches!(self.change, CountChange::Plus(_) | CountChange::Instead)
                    && self.players.is_some()
                    && !self.permanents
                    && self.counter.is_none()
                    && !self.effect_only
            }
        }
    }

    /// Whether the rule creates a token that its ability defines.
    #[must_use]
    pub const fn names_tokens(&self) -> bool {
        match self.change {
            CountChange::Also
            | CountChange::AlsoFixed(_)
            | CountChange::Instead
            | CountChange::MayCopyAttached { .. }
            | CountChange::MayCopyOtherCreature
            | CountChange::Each => true,
            CountChange::Times(_)
            | CountChange::Plus(_)
            | CountChange::Half
            | CountChange::Computed { .. }
            | CountChange::Becomes(_)
            | CountChange::KindsOfSource => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_token_copy_operands_are_closed() {
        for creature in [false, true] {
            let rule = CountRule {
                event: CountEvent::FirstTokens,
                change: CountChange::MayCopyAttached { creature },
                effect_only: false,
                by: CountPlayers::You,
                players: None,
                permanents: false,
                counter: None,
            };
            let operands = rule.operands();
            assert_eq!(CountRule::from_operands(&operands), Some(rule));
            for (slot, value) in [
                (0, 28 * 16 + 6),
                (0, 2 * 16 + 11),
                (0, 255 * 16 + 11),
                (1, 2),
                (2, 1),
                (3, 3),
                (4, 1),
                (5, 1),
                (6, 1),
            ] {
                let mut invalid = operands;
                invalid[slot] = value;
                assert_eq!(CountRule::from_operands(&invalid), None);
            }
        }
    }

    #[test]
    fn chosen_creature_requires_unfiltered_first_creation() {
        let rule = CountRule {
            event: CountEvent::FirstTokens,
            change: CountChange::MayCopyOtherCreature,
            effect_only: false,
            by: CountPlayers::You,
            players: None,
            permanents: false,
            counter: None,
        };
        let operands = rule.operands();
        assert!(rule.names_tokens());
        assert_eq!(operands[0], 28 * 16 + 12);
        assert_eq!(CountRule::from_operands(&operands), Some(rule));
        for (slot, value) in [
            (0, 2 * 16 + 12),
            (0, 28 * 16 + 13),
            (1, 1),
            (2, 1),
            (3, 3),
            (4, 1),
            (5, 1),
            (6, 1),
        ] {
            let mut invalid = operands;
            invalid[slot] = value;
            assert_eq!(CountRule::from_operands(&invalid), None);
        }
    }

    #[test]
    fn next_entry_accepts_only_a_fixed_counter_addition() {
        let rule = CountRule {
            event: CountEvent::NextEntry,
            change: CountChange::Plus(2),
            effect_only: false,
            by: CountPlayers::Any,
            players: None,
            permanents: true,
            counter: Some(crate::CounterKind::PlusOnePlusOne.runtime_tag()),
        };
        let operands = rule.operands();
        assert_eq!(operands[0], 27 * 16 + 2);
        assert_eq!(CountRule::from_operands(&operands), Some(rule));
        for (index, value) in [
            (0, 27 * 16 + 1),
            (0, 27 * 16 + 8),
            (0, 255 * 16 + 2),
            (1, 0),
            (1, i64::from(MAXIMUM_COUNT_RULE_AMOUNT) + 1),
            (2, 1),
            (3, 2),
            (4, 2),
            (5, 0),
            (6, -1),
            (6, i64::MAX),
        ] {
            let mut invalid = operands;
            invalid[index] = value;
            assert!(CountRule::from_operands(&invalid).is_none());
        }
    }
}
