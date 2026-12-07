use vizier_magic::VisibleManaRequirementKind as Kind;
use vizier_magic::state::{Color, GameInt, ManaRequirement};
use vizier_protocol::vizier::mtg::v2 as wire;

pub(crate) const fn encode_visible_kind(value: Kind) -> i32 {
    match value {
        Kind::Generic => wire::ManaRequirementKind::Generic as i32,
        Kind::White => wire::ManaRequirementKind::White as i32,
        Kind::Blue => wire::ManaRequirementKind::Blue as i32,
        Kind::Black => wire::ManaRequirementKind::Black as i32,
        Kind::Red => wire::ManaRequirementKind::Red as i32,
        Kind::Green => wire::ManaRequirementKind::Green as i32,
        Kind::Colorless => wire::ManaRequirementKind::Colorless as i32,
        Kind::Snow => wire::ManaRequirementKind::Snow as i32,
        Kind::HybridWhiteBlue => wire::ManaRequirementKind::HybridWhiteBlue as i32,
        Kind::HybridWhiteBlack => wire::ManaRequirementKind::HybridWhiteBlack as i32,
        Kind::HybridWhiteRed => wire::ManaRequirementKind::HybridWhiteRed as i32,
        Kind::HybridWhiteGreen => wire::ManaRequirementKind::HybridWhiteGreen as i32,
        Kind::HybridBlueBlack => wire::ManaRequirementKind::HybridBlueBlack as i32,
        Kind::HybridBlueRed => wire::ManaRequirementKind::HybridBlueRed as i32,
        Kind::HybridBlueGreen => wire::ManaRequirementKind::HybridBlueGreen as i32,
        Kind::HybridBlackRed => wire::ManaRequirementKind::HybridBlackRed as i32,
        Kind::HybridBlackGreen => wire::ManaRequirementKind::HybridBlackGreen as i32,
        Kind::HybridRedGreen => wire::ManaRequirementKind::HybridRedGreen as i32,
    }
}

pub(crate) const fn decode_hybrid_kind(value: i32) -> Option<Kind> {
    match value {
        x if x == wire::ManaRequirementKind::HybridWhiteBlue as i32 => Some(Kind::HybridWhiteBlue),
        x if x == wire::ManaRequirementKind::HybridWhiteBlack as i32 => {
            Some(Kind::HybridWhiteBlack)
        }
        x if x == wire::ManaRequirementKind::HybridWhiteRed as i32 => Some(Kind::HybridWhiteRed),
        x if x == wire::ManaRequirementKind::HybridWhiteGreen as i32 => {
            Some(Kind::HybridWhiteGreen)
        }
        x if x == wire::ManaRequirementKind::HybridBlueBlack as i32 => Some(Kind::HybridBlueBlack),
        x if x == wire::ManaRequirementKind::HybridBlueRed as i32 => Some(Kind::HybridBlueRed),
        x if x == wire::ManaRequirementKind::HybridBlueGreen as i32 => Some(Kind::HybridBlueGreen),
        x if x == wire::ManaRequirementKind::HybridBlackRed as i32 => Some(Kind::HybridBlackRed),
        x if x == wire::ManaRequirementKind::HybridBlackGreen as i32 => {
            Some(Kind::HybridBlackGreen)
        }
        x if x == wire::ManaRequirementKind::HybridRedGreen as i32 => Some(Kind::HybridRedGreen),
        _ => None,
    }
}

pub(crate) const fn encode_hybrid_colors(first: Color, second: Color) -> i32 {
    let kind = match (first, second) {
        (Color::White, Color::White) => Kind::White,
        (Color::Blue, Color::Blue) => Kind::Blue,
        (Color::Black, Color::Black) => Kind::Black,
        (Color::Red, Color::Red) => Kind::Red,
        (Color::Green, Color::Green) => Kind::Green,
        (Color::White, Color::Blue) | (Color::Blue, Color::White) => Kind::HybridWhiteBlue,
        (Color::White, Color::Black) | (Color::Black, Color::White) => Kind::HybridWhiteBlack,
        (Color::White, Color::Red) | (Color::Red, Color::White) => Kind::HybridWhiteRed,
        (Color::White, Color::Green) | (Color::Green, Color::White) => Kind::HybridWhiteGreen,
        (Color::Blue, Color::Black) | (Color::Black, Color::Blue) => Kind::HybridBlueBlack,
        (Color::Blue, Color::Red) | (Color::Red, Color::Blue) => Kind::HybridBlueRed,
        (Color::Blue, Color::Green) | (Color::Green, Color::Blue) => Kind::HybridBlueGreen,
        (Color::Black, Color::Red) | (Color::Red, Color::Black) => Kind::HybridBlackRed,
        (Color::Black, Color::Green) | (Color::Green, Color::Black) => Kind::HybridBlackGreen,
        (Color::Red, Color::Green) | (Color::Green, Color::Red) => Kind::HybridRedGreen,
    };
    encode_visible_kind(kind)
}

pub(crate) fn decode_hybrid_requirement(value: i32, amount: GameInt) -> Option<ManaRequirement> {
    let (first, second) = match decode_hybrid_kind(value)? {
        Kind::HybridWhiteBlue => (Color::White, Color::Blue),
        Kind::HybridWhiteBlack => (Color::White, Color::Black),
        Kind::HybridWhiteRed => (Color::White, Color::Red),
        Kind::HybridWhiteGreen => (Color::White, Color::Green),
        Kind::HybridBlueBlack => (Color::Blue, Color::Black),
        Kind::HybridBlueRed => (Color::Blue, Color::Red),
        Kind::HybridBlueGreen => (Color::Blue, Color::Green),
        Kind::HybridBlackRed => (Color::Black, Color::Red),
        Kind::HybridBlackGreen => (Color::Black, Color::Green),
        Kind::HybridRedGreen => (Color::Red, Color::Green),
        _ => return None,
    };
    Some(ManaRequirement::Hybrid(first, second, amount))
}
