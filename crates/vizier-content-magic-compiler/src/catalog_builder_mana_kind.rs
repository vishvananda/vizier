pub(crate) const fn mana_color_kind(value: ManaColor) -> ManaKind {
    match value {
        ManaColor::White => ManaKind::White,
        ManaColor::Blue => ManaKind::Blue,
        ManaColor::Black => ManaKind::Black,
        ManaColor::Red => ManaKind::Red,
        ManaColor::Green => ManaKind::Green,
        ManaColor::Colorless => ManaKind::Colorless,
    }
}
