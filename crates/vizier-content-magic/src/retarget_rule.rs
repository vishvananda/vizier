//! How an effect changes the targets of a spell or ability (rule 115.7). The
//! rule is one integer operand of the retarget action.
#![forbid(clippy::wildcard_enum_match_arm)]

/// Which targets change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetargetChange {
    /// "Choose new targets": each target can stay (rule 115.7d).
    MayKeep,
    /// "Change the target(s)": every target changes to another legal target,
    /// or none changes (rule 115.7a).
    All,
    /// One target changes to the object that the effect names (rule 115.7b).
    One,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetargetRule {
    pub change: RetargetChange,
    /// "The new target must be a player."
    pub players_only: bool,
    /// "You may": the chooser can leave every target as it is.
    pub may_decline: bool,
    /// "Change the target to another creature": the new target must be a
    /// creature. An object with several targets keeps them all.
    pub creatures_only: bool,
    pub control: RetargetControl,
}

/// Whether the effect first gives the chooser control of the spell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetargetControl {
    Kept,
    /// "Gain control of target spell. You may choose new targets for it."
    Taken,
}

impl RetargetRule {
    const PLAYERS: i64 = 4;
    const DECLINE: i64 = 8;
    const CREATURES: i64 = 16;
    const TAKEN: i64 = 32;

    #[must_use]
    pub const fn new(change: RetargetChange) -> Self {
        Self {
            change,
            players_only: false,
            may_decline: false,
            creatures_only: false,
            control: RetargetControl::Kept,
        }
    }

    #[must_use]
    pub const fn operand(self) -> i64 {
        let change = match self.change {
            RetargetChange::MayKeep => 0,
            RetargetChange::All => 1,
            RetargetChange::One => 2,
        };
        let players = if self.players_only { Self::PLAYERS } else { 0 };
        let decline = if self.may_decline { Self::DECLINE } else { 0 };
        let creatures = if self.creatures_only {
            Self::CREATURES
        } else {
            0
        };
        let taken = match self.control {
            RetargetControl::Kept => 0,
            RetargetControl::Taken => Self::TAKEN,
        };
        change | players | decline | creatures | taken
    }

    #[must_use]
    pub const fn from_operand(operand: i64) -> Option<Self> {
        let highest = 2 | Self::PLAYERS | Self::DECLINE | Self::CREATURES | Self::TAKEN;
        if operand < 0 || operand > highest {
            return None;
        }
        let change = match operand & 3 {
            0 => RetargetChange::MayKeep,
            1 => RetargetChange::All,
            2 => RetargetChange::One,
            _ => return None,
        };
        Some(Self {
            change,
            players_only: operand & Self::PLAYERS != 0,
            may_decline: operand & Self::DECLINE != 0,
            creatures_only: operand & Self::CREATURES != 0,
            control: if operand & Self::TAKEN == 0 {
                RetargetControl::Kept
            } else {
                RetargetControl::Taken
            },
        })
    }
}
