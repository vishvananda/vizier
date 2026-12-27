//! Operands of a damage effect that one resolution creates (rules 614 and
//! 615).
//! A program names them as integers; these types own the values.
#![forbid(clippy::wildcard_enum_match_arm)]

/// The damage the effect covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreventedDamage {
    All,
    Combat,
    Noncombat,
}

impl PreventedDamage {
    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::All => 0,
            Self::Combat => 1,
            Self::Noncombat => 2,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            0 => Some(Self::All),
            1 => Some(Self::Combat),
            2 => Some(Self::Noncombat),
            _ => None,
        }
    }

    #[must_use]
    pub const fn covers(self, combat: bool) -> bool {
        match self {
            Self::All => true,
            Self::Combat => combat,
            Self::Noncombat => !combat,
        }
    }
}

/// The players the effect protects, relative to its controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectedPlayers {
    None,
    Controller,
    Each,
    Opponents,
    /// The player chosen for the rule's source.
    Chosen,
    /// The player that the rule's source enchants.
    Enchanted,
}

impl ProtectedPlayers {
    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::None => 0,
            Self::Controller => 1,
            Self::Each => 2,
            Self::Opponents => 3,
            Self::Chosen => 23,
            Self::Enchanted => 24,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            0 => Some(Self::None),
            1 => Some(Self::Controller),
            2 => Some(Self::Each),
            3 => Some(Self::Opponents),
            23 => Some(Self::Chosen),
            24 => Some(Self::Enchanted),
            _ => None,
        }
    }
}

/// How a created damage effect names one side of the damage: its sources,
/// its objects among the recipients, or the recipient it redirects to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageSideForm {
    /// No operand: the effect does not limit this side by an object.
    Any,
    /// One player or object that is locked when the effect is created.
    Bound,
    /// A set of objects that is read when damage would be dealt.
    Described,
    /// The source that a player chose, then the kind and the mask of the
    /// properties that it must have. Only the source side takes this form.
    Chosen,
    /// Redirection only: the controller of the damage's source as the damage
    /// would be dealt (rule 614.9).
    SourceController,
    /// A described set, then one value that its predicate reads and that the
    /// effect keeps: a chosen color or a player. Only the source side takes
    /// this form.
    DescribedKeeping,
}

impl DamageSideForm {
    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::Any => 0,
            Self::Bound => 1,
            Self::Described => 2,
            Self::Chosen => 3,
            Self::SourceController => 4,
            Self::DescribedKeeping => 5,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            0 => Some(Self::Any),
            1 => Some(Self::Bound),
            2 => Some(Self::Described),
            3 => Some(Self::Chosen),
            4 => Some(Self::SourceController),
            5 => Some(Self::DescribedKeeping),
            _ => None,
        }
    }
}

/// The capture that holds the chosen damage source, or nothing.
pub const CHOSEN_DAMAGE_SOURCE_CAPTURE: u16 = 65_513;

/// The change tag of an effect that redirects damage instead of changing its
/// amount (rule 614.9). Every other tag is a `DamageChange` tag.
pub const REDIRECT_DAMAGE_CHANGE: i64 = -1;

/// What happens immediately after damage is prevented (rule 615.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreventionRider {
    None,
    /// The effect's controller gains that much life.
    ControllerGainsLife,
    /// The protected permanent gets that many +1/+1 counters.
    PlusOneCounters,
    /// The protected permanent gets a +1/+1 counter for each damage that would
    /// be dealt to it, also for damage that can't be prevented (rule 615.12).
    PlusOneCountersForDamage,
    /// The event body of the ability that created the effect runs.
    Body,
}

impl PreventionRider {
    /// Whether the rider also counts damage that the effect can't prevent.
    #[must_use]
    pub const fn counts_unpreventable(self) -> bool {
        match self {
            Self::None | Self::ControllerGainsLife | Self::PlusOneCounters | Self::Body => false,
            Self::PlusOneCountersForDamage => true,
        }
    }

    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::None => 0,
            Self::ControllerGainsLife => 1,
            Self::PlusOneCounters => 2,
            Self::PlusOneCountersForDamage => 3,
            Self::Body => 4,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            0 => Some(Self::None),
            1 => Some(Self::ControllerGainsLife),
            2 => Some(Self::PlusOneCounters),
            3 => Some(Self::PlusOneCountersForDamage),
            4 => Some(Self::Body),
            _ => None,
        }
    }
}
