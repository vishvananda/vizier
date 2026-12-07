use crate::state::{Color, ManaKind};

use super::VisibleManaRequirementKind;

impl VisibleManaRequirementKind {
    pub(crate) const fn from_hybrid_colors(first: Color, second: Color) -> Self {
        match (first, second) {
            (Color::White, Color::White) => Self::White,
            (Color::Blue, Color::Blue) => Self::Blue,
            (Color::Black, Color::Black) => Self::Black,
            (Color::Red, Color::Red) => Self::Red,
            (Color::Green, Color::Green) => Self::Green,
            (Color::White, Color::Blue) | (Color::Blue, Color::White) => Self::HybridWhiteBlue,
            (Color::White, Color::Black) | (Color::Black, Color::White) => Self::HybridWhiteBlack,
            (Color::White, Color::Red) | (Color::Red, Color::White) => Self::HybridWhiteRed,
            (Color::White, Color::Green) | (Color::Green, Color::White) => Self::HybridWhiteGreen,
            (Color::Blue, Color::Black) | (Color::Black, Color::Blue) => Self::HybridBlueBlack,
            (Color::Blue, Color::Red) | (Color::Red, Color::Blue) => Self::HybridBlueRed,
            (Color::Blue, Color::Green) | (Color::Green, Color::Blue) => Self::HybridBlueGreen,
            (Color::Black, Color::Red) | (Color::Red, Color::Black) => Self::HybridBlackRed,
            (Color::Black, Color::Green) | (Color::Green, Color::Black) => Self::HybridBlackGreen,
            (Color::Red, Color::Green) | (Color::Green, Color::Red) => Self::HybridRedGreen,
        }
    }

    pub(crate) fn can_be_paid_by(self, kind: ManaKind) -> bool {
        match self {
            Self::Generic => true,
            Self::White => kind == ManaKind::White,
            Self::Blue => kind == ManaKind::Blue,
            Self::Black => kind == ManaKind::Black,
            Self::Red => kind == ManaKind::Red,
            Self::Green => kind == ManaKind::Green,
            Self::HybridWhiteBlue => kind == ManaKind::White || kind == ManaKind::Blue,
            Self::HybridWhiteBlack => kind == ManaKind::White || kind == ManaKind::Black,
            Self::HybridWhiteRed => kind == ManaKind::White || kind == ManaKind::Red,
            Self::HybridWhiteGreen => kind == ManaKind::White || kind == ManaKind::Green,
            Self::HybridBlueBlack => kind == ManaKind::Blue || kind == ManaKind::Black,
            Self::HybridBlueRed => kind == ManaKind::Blue || kind == ManaKind::Red,
            Self::HybridBlueGreen => kind == ManaKind::Blue || kind == ManaKind::Green,
            Self::HybridBlackRed => kind == ManaKind::Black || kind == ManaKind::Red,
            Self::HybridBlackGreen => kind == ManaKind::Black || kind == ManaKind::Green,
            Self::HybridRedGreen => kind == ManaKind::Red || kind == ManaKind::Green,
            Self::Colorless => kind == ManaKind::Colorless,
            Self::Snow => false,
        }
    }
}
