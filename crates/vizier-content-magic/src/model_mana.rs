use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManaColor {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

impl ManaColor {
    pub const ALL: [Self; 5] = [Self::White, Self::Blue, Self::Black, Self::Red, Self::Green];

    /// Returns the stable bit used by the runtime color-set representation.
    #[must_use]
    pub const fn runtime_bit(self) -> u8 {
        color_bit(self)
    }

    /// Inverts [`Self::runtime_bit`] for the five colors a color set can hold.
    ///
    /// Colorless has no bit, so a zero or combined mask has no single color
    /// and this returns `None` rather than an arbitrary member.
    #[must_use]
    pub fn from_runtime_bit(bit: u8) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|color| color.runtime_bit() == bit)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ColorSet(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSetError {
    ReservedBits(u8),
}

impl fmt::Display for ColorSetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReservedBits(bits) => {
                write!(formatter, "color set contains reserved bits: {bits:#010b}")
            }
        }
    }
}

impl std::error::Error for ColorSetError {}

impl ColorSet {
    /// Constructs a color set from its stable five-bit representation.
    ///
    /// # Errors
    ///
    /// Returns an error when a reserved bit is set.
    pub const fn from_bits(bits: u8) -> Result<Self, ColorSetError> {
        if bits & !0b1_1111 == 0 {
            Ok(Self(bits))
        } else {
            Err(ColorSetError::ReservedBits(bits & !0b1_1111))
        }
    }

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    #[must_use]
    pub const fn contains(self, color: ManaColor) -> bool {
        self.0 & color_bit(color) != 0
    }

    pub fn insert(&mut self, color: ManaColor) {
        self.0 |= color_bit(color);
    }
}

const fn color_bit(color: ManaColor) -> u8 {
    match color {
        ManaColor::White => 1 << 0,
        ManaColor::Blue => 1 << 1,
        ManaColor::Black => 1 << 2,
        ManaColor::Red => 1 << 3,
        ManaColor::Green => 1 << 4,
        ManaColor::Colorless => 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManaKind {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManaSymbol {
    Generic(u32),
    Kind(ManaKind),
    Variable,
    Snow,
    Hybrid(ManaKind, ManaKind),
    Phyrexian(ManaKind),
    GenericHybrid(u8, ManaKind),
    /// A hybrid Phyrexian symbol: either color or 2 life (rule 107.4f).
    PhyrexianHybrid(ManaKind, ManaKind),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManaCostExpr {
    pub symbols: Vec<ManaSymbol>,
}
