//! The source qualities in CR 702.11's qualified hexproof keywords.
use super::{ColorSet, ManaColor};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HexproofFromQuality {
    White,
    Blue,
    Black,
    Red,
    Green,
    Monocolored,
}

impl HexproofFromQuality {
    pub const ALL: [Self; 6] = [
        Self::White,
        Self::Blue,
        Self::Black,
        Self::Red,
        Self::Green,
        Self::Monocolored,
    ];

    #[must_use]
    pub const fn oracle_name(self) -> &'static str {
        match self {
            Self::White => "Hexproof from white",
            Self::Blue => "Hexproof from blue",
            Self::Black => "Hexproof from black",
            Self::Red => "Hexproof from red",
            Self::Green => "Hexproof from green",
            Self::Monocolored => "Hexproof from monocolored",
        }
    }

    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::White => 32,
            Self::Blue => 33,
            Self::Black => 34,
            Self::Red => 35,
            Self::Green => 36,
            Self::Monocolored => 37,
        }
    }

    /// Multicolored sources still have each of their component colors;
    /// monocolored means exactly one color, never colorless.
    #[must_use]
    pub const fn matches(self, colors: ColorSet) -> bool {
        match self {
            Self::White => colors.contains(ManaColor::White),
            Self::Blue => colors.contains(ManaColor::Blue),
            Self::Black => colors.contains(ManaColor::Black),
            Self::Red => colors.contains(ManaColor::Red),
            Self::Green => colors.contains(ManaColor::Green),
            Self::Monocolored => colors.bits().is_power_of_two(),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::GrantedKeyword;

    pub(crate) fn qualities_match_colors_and_keep_distinct_stable_keyword_tags() {
        for (index, quality) in HexproofFromQuality::ALL.into_iter().enumerate() {
            let keyword = GrantedKeyword::HexproofFrom(quality);
            assert_eq!(keyword.runtime_tag(), 32 + i64::try_from(index).unwrap());
            assert_eq!(
                GrantedKeyword::from_runtime_tag(keyword.runtime_tag()),
                Some(keyword)
            );
            assert_eq!(keyword.oracle_name(), quality.oracle_name());
            for bits in 0..32 {
                let colors = ColorSet::from_bits(bits).unwrap();
                let expected = if index == 5 {
                    matches!(bits, 1 | 2 | 4 | 8 | 16)
                } else {
                    bits & (1 << index) != 0
                };
                assert_eq!(quality.matches(colors), expected);
            }
        }
        assert_eq!(GrantedKeyword::from_runtime_tag(38), None);
    }
}
