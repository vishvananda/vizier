//! The mana that a mana ability activation names.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::ManaKind;

/// The colors of a combination, in the order of their counts.
const COLORS: [ManaKind; 5] = [
    ManaKind::White,
    ManaKind::Blue,
    ManaKind::Black,
    ManaKind::Red,
    ManaKind::Green,
];
const BITS: u32 = 6;

/// One kind for all the mana of an activation, or a count of each color for
/// an ability that adds mana "in any combination" of colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManaPick {
    Kind(ManaKind),
    Combination(ManaCombination),
    /// A whole-output replacement competes with one or more multipliers.
    /// The amount index names the ascending, deduplicated results of rule 616.
    Replacement {
        kind: ManaKind,
        amount_index: u8,
    },
}

/// At least two colors, each with its count. One number holds it: six bits
/// for each color, white in the lowest bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ManaCombination(u32);

impl ManaCombination {
    /// The largest count of one color.
    pub const MOST: u32 = (1 << BITS) - 1;

    /// Counts in the order white, blue, black, red, green. A combination of
    /// fewer than two colors is one kind, and has no second form here.
    #[must_use]
    pub fn new(counts: [u32; 5]) -> Option<Self> {
        if counts.iter().any(|count| *count > Self::MOST)
            || counts.iter().filter(|count| **count != 0).count() < 2
        {
            return None;
        }
        Some(Self(
            counts
                .iter()
                .rev()
                .fold(0, |code, count| (code << BITS) | count),
        ))
    }

    #[must_use]
    pub fn from_code(code: u32) -> Option<Self> {
        if code >> (BITS * 5) != 0 {
            return None;
        }
        Self::new(Self(code).counts())
    }

    #[must_use]
    pub const fn code(self) -> u32 {
        self.0
    }

    #[must_use]
    pub fn counts(self) -> [u32; 5] {
        let mut counts = [0; 5];
        let mut rest = self.0;
        for count in &mut counts {
            *count = rest & Self::MOST;
            rest >>= BITS;
        }
        counts
    }

    #[must_use]
    pub fn total(self) -> u32 {
        self.counts().iter().sum()
    }

    /// Each color of the combination with its count.
    pub fn parts(self) -> impl Iterator<Item = (ManaKind, u32)> {
        COLORS
            .into_iter()
            .zip(self.counts())
            .filter(|(_, count)| *count != 0)
    }
}

impl From<ManaKind> for ManaPick {
    fn from(kind: ManaKind) -> Self {
        Self::Kind(kind)
    }
}

impl ManaPick {
    #[must_use]
    pub const fn kind(self) -> Option<ManaKind> {
        match self {
            Self::Kind(kind) | Self::Replacement { kind, .. } => Some(kind),
            Self::Combination(_) => None,
        }
    }

    /// The kind that the ability's program receives. The engine divides the
    /// mana of a combination after the program.
    #[must_use]
    pub fn program_kind(self) -> ManaKind {
        match self {
            Self::Kind(kind) | Self::Replacement { kind, .. } => kind,
            Self::Combination(combination) => combination
                .parts()
                .next()
                .map_or(ManaKind::Colorless, |(kind, _)| kind),
        }
    }

    #[allow(
        clippy::should_implement_trait,
        reason = "canonical domain hash method matching internal state encoders"
    )]
    pub fn hash(self, hash: &mut vizier_core::CanonicalHasher) {
        match self {
            Self::Kind(kind) => hash.tag(kind as u8 + 1),
            Self::Replacement { kind, amount_index } => {
                hash.tag(u8::MAX - 1);
                hash.tag(kind as u8);
                hash.tag(amount_index);
            }
            Self::Combination(combination) => {
                hash.tag(u8::MAX);
                hash.u32(combination.code());
            }
        }
    }
}
