//! The symbols of a mana cost that a resolving instruction asks a player to
//! pay (rule 107.4).

#![forbid(clippy::wildcard_enum_match_arm)]

use crate::Register;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ManaCostColor {
    White,
    Blue,
    Black,
    Red,
    Green,
}

impl ManaCostColor {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::White => 1,
            Self::Blue => 2,
            Self::Black => 3,
            Self::Red => 4,
            Self::Green => 5,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::White),
            2 => Some(Self::Blue),
            3 => Some(Self::Black),
            4 => Some(Self::Red),
            5 => Some(Self::Green),
            _ => None,
        }
    }
}

/// One mana symbol. A Phyrexian or monocolored hybrid symbol has no form: a
/// payment at resolution cannot elect between their ways to be paid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ManaCostSymbol {
    Generic(u32),
    Colored(ManaCostColor),
    Hybrid(ManaCostColor, ManaCostColor),
    Colorless,
    Snow,
}

/// The cost operand of a payment instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManaCostOperand {
    pub symbols: Vec<ManaCostSymbol>,
    /// The generic mana that a computed `X` adds (rules 107.3 and 601.2f).
    pub generic: Option<Register>,
    /// The instruction requires the payment (rule 118.12). Activating mana
    /// abilities is never required (rule 118.3c), so the payer can decline
    /// unless the mana pool already holds enough mana.
    pub mandatory: bool,
    /// The object whose mana cost is paid too, as its symbols are printed.
    /// X is 0 unless the object is a spell on the stack (rules 107.3g and
    /// 107.3i). An object with no mana cost cannot be paid for (rule 118.6).
    pub of: Option<Register>,
    /// The generic mana that is taken off the cost of that object (rule
    /// 601.2f).
    pub less: u32,
    /// The payer pays the symbols and any amount of mana more in one payment:
    /// each mana that it spends above the symbols is added to
    /// `GATHERED_AMOUNT_CAPTURE` (rules 107.3f and 118.3). `generic` is the
    /// greatest amount when there is one, and then there are no symbols.
    pub any: bool,
    /// The symbols are one unit that the payer pays a whole number of times,
    /// at least once, in one payment. That number is added to
    /// `GATHERED_AMOUNT_CAPTURE` (rules 118.3 and 601.2f).
    /// When present, `generic` bounds the number of repetitions.
    pub repeated: bool,
}
