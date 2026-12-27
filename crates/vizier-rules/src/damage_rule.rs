//! A rule of a static ability that changes damage before it is dealt (rules
//! 614.1a and 615.1). The program that states it holds the rule; its inputs
//! are registers, and a reader of the program maps them to what they name.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::{ObjectPredicate, PreventedDamage, ProtectedPlayers};

/// The most events one rule names.
pub const MAXIMUM_DAMAGE_RULE_EVENTS: usize = 2;

/// The change of the amount of one damage part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DamageChange {
    PreventAll,
    /// Prevent this much of the damage.
    Prevent(u32),
    /// Prevent all the damage except this much.
    PreventAllBut(u32),
    PreventHalfRoundedUp,
    PreventHalfRoundedDown,
    /// The source deals this many times the damage (rule 614.1a).
    Multiply(u32),
    /// The source deals this much more damage.
    Add(u32),
    /// The source deals this much less damage, which is not prevention.
    Subtract(u32),
    /// The source deals half the damage, which is not prevention.
    HalveRoundedUp,
    HalveRoundedDown,
    /// The damage is not dealt, which is not prevention.
    Cancel,
    /// The source deals this much damage instead (rule 614.1a).
    Set(u32),
    /// Prevent all the damage, then run the event body of the ability for
    /// what was prevented (rule 615.5).
    PreventAllForBody,
    /// The same, with a body for "that many": the damage that the rule saw,
    /// also where it can't be prevented (rule 615.12).
    PreventAllForBodyOfDamage,
    /// An amount below the power of the rule's source becomes that power
    /// (rule 614.1a). The reader of the rule binds it to a `Set`.
    RaiseToSourcePower,
    /// The damage is not dealt, and the body of the ability runs in place of
    /// it for the amount (rule 614.1a). This is not prevention.
    CancelForBody,
    /// This much more damage: the power of the rule's source. The reader of
    /// the rule binds this and the one below to their number.
    AddSourcePower,
    /// This much more: the counters of one kind on the rule's source.
    AddSourceCounters(u32),
}

/// What a change does to one positive amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageAmountChange {
    /// A prevention shield of this size applies to the part (rule 615.7).
    Prevent(i64),
    /// The part has this amount instead.
    Replace(i64),
}

impl DamageChange {
    /// Prevention, which unpreventable damage ignores (rule 615.12).
    #[must_use]
    pub const fn prevents(self) -> bool {
        match self {
            Self::PreventAll
            | Self::Prevent(_)
            | Self::PreventAllBut(_)
            | Self::PreventHalfRoundedUp
            | Self::PreventHalfRoundedDown
            | Self::PreventAllForBody
            | Self::PreventAllForBodyOfDamage => true,
            Self::Multiply(_)
            | Self::Add(_)
            | Self::Subtract(_)
            | Self::HalveRoundedUp
            | Self::HalveRoundedDown
            | Self::Cancel
            | Self::Set(_)
            | Self::RaiseToSourcePower
            | Self::CancelForBody
            | Self::AddSourcePower
            | Self::AddSourceCounters(_) => false,
        }
    }

    /// The change of one amount. `None` is an amount that cannot be
    /// represented.
    #[must_use]
    pub fn of(self, amount: i64) -> Option<DamageAmountChange> {
        use DamageAmountChange::{Prevent, Replace};
        Some(match self {
            Self::PreventAll | Self::PreventAllForBody | Self::PreventAllForBodyOfDamage => {
                Prevent(amount)
            }
            Self::Prevent(count) => Prevent(i64::from(count)),
            Self::PreventAllBut(kept) => Prevent(amount.checked_sub(i64::from(kept))?.max(0)),
            // Half of the damage, rounded as the text says (rule 107.1a).
            Self::PreventHalfRoundedUp => Prevent(amount / 2 + amount % 2),
            Self::PreventHalfRoundedDown => Prevent(amount / 2),
            Self::Multiply(times) => Replace(amount.checked_mul(i64::from(times))?),
            Self::Add(more) => Replace(amount.checked_add(i64::from(more))?),
            Self::Subtract(less) => Replace(amount.checked_sub(i64::from(less))?.max(0)),
            Self::HalveRoundedUp => Replace(amount / 2 + amount % 2),
            Self::HalveRoundedDown => Replace(amount / 2),
            Self::Cancel | Self::CancelForBody => Replace(0),
            Self::Set(dealt) => Replace(i64::from(dealt)),
            Self::RaiseToSourcePower | Self::AddSourcePower | Self::AddSourceCounters(_) => {
                return None;
            }
        })
    }

    /// A change that states something: each number is positive.
    #[must_use]
    pub const fn is_valid(self) -> bool {
        match self {
            Self::PreventAll
            | Self::PreventHalfRoundedUp
            | Self::PreventHalfRoundedDown
            | Self::HalveRoundedUp
            | Self::HalveRoundedDown
            | Self::Cancel
            | Self::PreventAllForBody
            | Self::PreventAllForBodyOfDamage
            | Self::RaiseToSourcePower
            | Self::CancelForBody
            | Self::AddSourcePower
            | Self::AddSourceCounters(_) => true,
            Self::Prevent(count)
            | Self::PreventAllBut(count)
            | Self::Add(count)
            | Self::Subtract(count)
            | Self::Set(count) => count > 0,
            Self::Multiply(times) => times > 1,
        }
    }

    #[must_use]
    pub const fn tags(self) -> (u8, u32) {
        match self {
            Self::PreventAll => (0, 0),
            Self::Prevent(count) => (1, count),
            Self::PreventAllBut(count) => (2, count),
            Self::PreventHalfRoundedUp => (3, 0),
            Self::PreventHalfRoundedDown => (4, 0),
            Self::Multiply(times) => (5, times),
            Self::Add(count) => (6, count),
            Self::Subtract(count) => (7, count),
            Self::HalveRoundedUp => (8, 0),
            Self::HalveRoundedDown => (9, 0),
            Self::Cancel => (10, 0),
            Self::PreventAllForBody => (13, 0),
            Self::PreventAllForBodyOfDamage => (14, 0),
            Self::Set(dealt) => (15, dealt),
            Self::RaiseToSourcePower => (16, 0),
            Self::CancelForBody => (36, 0),
            Self::AddSourcePower => (37, 0),
            Self::AddSourceCounters(kind) => (38, kind),
        }
    }

    #[must_use]
    pub const fn from_tags(tag: u8, value: u32) -> Option<Self> {
        match (tag, value) {
            (0, 0) => Some(Self::PreventAll),
            (1, count) => Some(Self::Prevent(count)),
            (2, count) => Some(Self::PreventAllBut(count)),
            (3, 0) => Some(Self::PreventHalfRoundedUp),
            (4, 0) => Some(Self::PreventHalfRoundedDown),
            (5, times) => Some(Self::Multiply(times)),
            (6, count) => Some(Self::Add(count)),
            (7, count) => Some(Self::Subtract(count)),
            (8, 0) => Some(Self::HalveRoundedUp),
            (9, 0) => Some(Self::HalveRoundedDown),
            (10, 0) => Some(Self::Cancel),
            (13, 0) => Some(Self::PreventAllForBody),
            (14, 0) => Some(Self::PreventAllForBodyOfDamage),
            (15, dealt) => Some(Self::Set(dealt)),
            (16, 0) => Some(Self::RaiseToSourcePower),
            (36, 0) => Some(Self::CancelForBody),
            (37, 0) => Some(Self::AddSourcePower),
            (38, kind) => Some(Self::AddSourceCounters(kind)),
            _ => None,
        }
    }
}

/// What kind of thing the damage source must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DamageSourceKind {
    Any,
    Permanent,
    Spell,
}

impl DamageSourceKind {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Any => 0,
            Self::Permanent => 1,
            Self::Spell => 2,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::Any),
            1 => Some(Self::Permanent),
            2 => Some(Self::Spell),
            _ => None,
        }
    }
}

/// The objects on one side of the damage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DamageParty<I> {
    /// The objects that the players of the same event control, as in "that
    /// player or a permanent they control".
    OfThosePlayers,
    Any,
    /// The object that the rule's source is attached to.
    Host,
    /// The objects that satisfy the predicate, whose atoms read `inputs`.
    Described {
        predicate: ObjectPredicate,
        inputs: Vec<I>,
    },
}

impl<I> DamageParty<I> {
    fn inputs(&self) -> &[I] {
        match self {
            Self::Any | Self::Host | Self::OfThosePlayers => &[],
            Self::Described { inputs, .. } => inputs,
        }
    }

    fn inputs_mut(&mut self) -> &mut [I] {
        match self {
            Self::Any | Self::Host | Self::OfThosePlayers => &mut [],
            Self::Described { inputs, .. } => inputs,
        }
    }

    fn try_map<J>(&self, map: &mut impl FnMut(&I) -> Option<J>) -> Option<DamageParty<J>> {
        Some(match self {
            Self::Any => DamageParty::Any,
            Self::Host => DamageParty::Host,
            Self::OfThosePlayers => DamageParty::OfThosePlayers,
            Self::Described { predicate, inputs } => DamageParty::Described {
                predicate: predicate.clone(),
                inputs: inputs.iter().map(map).collect::<Option<Vec<_>>>()?,
            },
        })
    }
}

/// One description of damage that a rule changes: its kind, its source and
/// its recipients.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageMatch<I> {
    pub damage: PreventedDamage,
    pub source_kind: DamageSourceKind,
    pub source: DamageParty<I>,
    /// The players among the recipients, relative to the rule's controller.
    pub players: ProtectedPlayers,
    /// The objects among the recipients. `None` is no object.
    pub objects: Option<DamageParty<I>>,
}

/// The amounts of one damage part that a rule reads, as "3 or more damage".
/// The amount is the one that the part has when the rule would apply (rule
/// 616.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DamageThreshold {
    AtLeast(u32),
    AtMost(u32),
}

impl DamageThreshold {
    #[must_use]
    pub const fn admits(self, amount: i64) -> bool {
        match self {
            Self::AtLeast(bound) => amount >= bound as i64,
            Self::AtMost(bound) => amount <= bound as i64,
        }
    }

    /// The operands, as the program holds them.
    #[must_use]
    pub const fn tags(self) -> (u8, u32) {
        match self {
            Self::AtLeast(bound) => (1, bound),
            Self::AtMost(bound) => (2, bound),
        }
    }

    #[must_use]
    pub const fn from_tags(form: u8, bound: u32) -> Option<Self> {
        match (form, bound) {
            (1, 1..) => Some(Self::AtLeast(bound)),
            (2, 1..) => Some(Self::AtMost(bound)),
            _ => None,
        }
    }
}

/// A rule that changes each damage part that some event describes. It applies
/// once to the damage that one player or object takes (rules 614.5 and 616.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageRule<I> {
    pub events: Vec<DamageMatch<I>>,
    /// The amounts that the events name. `None` is every amount.
    pub threshold: Option<DamageThreshold>,
    pub change: DamageChange,
    /// The counters that change on the rule's source as the rule applies.
    pub counters: Option<DamageCounters>,
}

/// What a rule does with the counters of its source as it applies (rules
/// 614.1a and 615.5). The instruction takes place also for damage that can't
/// be prevented (rule 615.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DamageCounters {
    /// The runtime tag of the counter kind.
    pub kind: i64,
    /// The counters are removed, not put.
    pub remove: bool,
    pub count: DamageCounterCount,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DamageCounterCount {
    /// As many as the damage that the rule replaces.
    Damage,
    /// This many for each source whose damage the rule replaces.
    EachSource(u32),
    /// This many once, for all the simultaneous damage.
    Once(u32),
}

impl DamageCounters {
    /// The operands after the counter kind, as the program holds them.
    #[must_use]
    pub const fn tags(self) -> (i64, u8, u8, u32) {
        let (form, count) = match self.count {
            DamageCounterCount::Damage => (0, 0),
            DamageCounterCount::EachSource(count) => (1, count),
            DamageCounterCount::Once(count) => (2, count),
        };
        (self.kind, self.remove as u8, form, count)
    }

    #[must_use]
    pub const fn from_tags(kind: i64, remove: u8, form: u8, count: u32) -> Option<Self> {
        let remove = match remove {
            0 => false,
            1 => true,
            _ => return None,
        };
        let count = match (form, count) {
            (0, 0) => DamageCounterCount::Damage,
            (1, 1..) => DamageCounterCount::EachSource(count),
            (2, 1..) => DamageCounterCount::Once(count),
            _ => return None,
        };
        Some(Self {
            kind,
            remove,
            count,
        })
    }
}

impl<I> DamageRule<I> {
    /// The inputs of every predicate, in the order of the events.
    pub fn inputs(&self) -> impl Iterator<Item = &I> {
        self.events.iter().flat_map(|event| {
            event
                .source
                .inputs()
                .iter()
                .chain(event.objects.iter().flat_map(DamageParty::inputs))
        })
    }

    pub fn inputs_mut(&mut self) -> impl Iterator<Item = &mut I> {
        self.events.iter_mut().flat_map(|event| {
            event
                .source
                .inputs_mut()
                .iter_mut()
                .chain(event.objects.iter_mut().flat_map(DamageParty::inputs_mut))
        })
    }

    /// The same rule with each input mapped. `None` when `map` refuses one.
    pub fn try_map<J>(&self, mut map: impl FnMut(&I) -> Option<J>) -> Option<DamageRule<J>> {
        Some(DamageRule {
            threshold: self.threshold,
            events: self
                .events
                .iter()
                .map(|event| {
                    Some(DamageMatch {
                        damage: event.damage,
                        source_kind: event.source_kind,
                        source: event.source.try_map(&mut map)?,
                        players: event.players,
                        objects: match &event.objects {
                            None => None,
                            Some(objects) => Some(objects.try_map(&mut map)?),
                        },
                    })
                })
                .collect::<Option<Vec<_>>>()?,
            change: self.change,
            counters: self.counters,
        })
    }

    /// Whether the rule does something beside the change of the amount. It
    /// then takes place also for damage that can't be prevented (rule
    /// 615.12).
    #[must_use]
    pub fn acts_beside_amount(&self) -> bool {
        self.counters.is_some()
            || matches!(
                self.change,
                DamageChange::PreventAllForBody
                    | DamageChange::PreventAllForBodyOfDamage
                    | DamageChange::CancelForBody
            )
    }

    /// The bounded shape of a rule: some events, each with a recipient, and a
    /// change that states something. Counters change only as all the damage
    /// is replaced, so their number is clear.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.change.is_valid()
            && (self.counters.is_none()
                || matches!(self.change, DamageChange::PreventAll | DamageChange::Cancel))
            && !self.events.is_empty()
            && self.events.len() <= MAXIMUM_DAMAGE_RULE_EVENTS
            && self
                .events
                .iter()
                .all(|event| event.players != ProtectedPlayers::None || event.objects.is_some())
    }
}
