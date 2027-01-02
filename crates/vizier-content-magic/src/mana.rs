//! Mana-kind program tags and the kind sets a variable cost may admit.

use std::fmt;

use crate::ManaKind;

/// The mana kinds one cost restriction admits, as a stable six-bit set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ManaKindSet(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManaKindSetError {
    ReservedBits(u8),
}

impl fmt::Display for ManaKindSetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReservedBits(bits) => {
                write!(
                    formatter,
                    "mana-kind set contains reserved bits: {bits:#010b}"
                )
            }
        }
    }
}

impl std::error::Error for ManaKindSetError {}

pub const MANA_KINDS: [ManaKind; 6] = [
    ManaKind::White,
    ManaKind::Blue,
    ManaKind::Black,
    ManaKind::Red,
    ManaKind::Green,
    ManaKind::Colorless,
];

impl ManaKindSet {
    /// Constructs a variable-mana restriction from its stable six-bit form.
    ///
    /// # Errors
    ///
    /// Returns [`ManaKindSetError::ReservedBits`] when a bit outside the six
    /// supported mana kinds is set.
    pub const fn from_bits(bits: u8) -> Result<Self, ManaKindSetError> {
        if bits & !0b11_1111 == 0 {
            Ok(Self(bits))
        } else {
            Err(ManaKindSetError::ReservedBits(bits & !0b11_1111))
        }
    }

    #[must_use]
    pub const fn singleton(kind: ManaKind) -> Self {
        Self(mana_kind_bit(kind))
    }

    #[must_use]
    pub fn from_kinds(kinds: impl IntoIterator<Item = ManaKind>) -> Self {
        Self(
            kinds
                .into_iter()
                .fold(0, |bits, kind| bits | mana_kind_bit(kind)),
        )
    }

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    #[must_use]
    pub const fn contains(self, kind: ManaKind) -> bool {
        self.0 & mana_kind_bit(kind) != 0
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The one admitted kind, when exactly one kind is admitted.
    ///
    /// Single-kind restrictions keep the representation every stable tag,
    /// hash and codec used before sets existed.
    #[must_use]
    pub fn single_kind(self) -> Option<ManaKind> {
        let mut kinds = self.kinds();
        match kinds.as_slice() {
            [_] => kinds.pop(),
            _ => None,
        }
    }

    #[must_use]
    pub fn kinds(self) -> Vec<ManaKind> {
        MANA_KINDS
            .into_iter()
            .filter(|kind| self.contains(*kind))
            .collect()
    }
}

pub(crate) const fn mana_kind_bit(kind: ManaKind) -> u8 {
    1 << match kind {
        ManaKind::White => 0,
        ManaKind::Blue => 1,
        ManaKind::Black => 2,
        ManaKind::Red => 3,
        ManaKind::Green => 4,
        ManaKind::Colorless => 5,
    }
}

/// The stable integer a rule program uses to name one mana kind.
#[must_use]
pub const fn mana_kind_program_tag(kind: ManaKind) -> i64 {
    match kind {
        ManaKind::White => 0,
        ManaKind::Blue => 1,
        ManaKind::Black => 2,
        ManaKind::Red => 3,
        ManaKind::Green => 4,
        ManaKind::Colorless => 5,
    }
}

/// The mana kind a rule program's integer operand names.
#[must_use]
pub const fn mana_kind_from_program_tag(tag: i64) -> Option<ManaKind> {
    match tag {
        0 => Some(ManaKind::White),
        1 => Some(ManaKind::Blue),
        2 => Some(ManaKind::Black),
        3 => Some(ManaKind::Red),
        4 => Some(ManaKind::Green),
        5 => Some(ManaKind::Colorless),
        _ => None,
    }
}
