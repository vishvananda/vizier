//! The printed gift is independent of the opponent chosen when casting it.
#![forbid(clippy::wildcard_enum_match_arm)]

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GiftKind {
    Food,
    Card,
    TappedFish,
    ExtraTurn,
    Treasure,
    Octopus,
}

impl GiftKind {
    /// Stable catalog tags, in Comprehensive Rules order (CR 702.174d–i).
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Food => 1,
            Self::Card => 2,
            Self::TappedFish => 3,
            Self::ExtraTurn => 4,
            Self::Treasure => 5,
            Self::Octopus => 6,
        }
    }

    /// Unknown tags are refused rather than interpreted as a nearby gift.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Food),
            2 => Some(Self::Card),
            3 => Some(Self::TappedFish),
            4 => Some(Self::ExtraTurn),
            5 => Some(Self::Treasure),
            6 => Some(Self::Octopus),
            _ => None,
        }
    }

    #[must_use]
    pub const fn oracle_text(self) -> &'static str {
        match self {
            Self::Food => "Gift a Food",
            Self::Card => "Gift a card",
            Self::TappedFish => "Gift a tapped Fish",
            Self::ExtraTurn => "Gift an extra turn",
            Self::Treasure => "Gift a Treasure",
            Self::Octopus => "Gift an Octopus",
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::GiftKind;

    pub(crate) fn stable_gift_tags_roundtrip_and_refuse_unknown_values() {
        let kinds = [
            GiftKind::Food,
            GiftKind::Card,
            GiftKind::TappedFish,
            GiftKind::ExtraTurn,
            GiftKind::Treasure,
            GiftKind::Octopus,
        ];
        for (index, kind) in kinds.into_iter().enumerate() {
            assert_eq!(usize::from(kind.tag()), index + 1);
            assert_eq!(GiftKind::from_tag(kind.tag()), Some(kind));
        }
        for tag in [0, 7, 255] {
            assert_eq!(GiftKind::from_tag(tag), None);
        }
    }
}
