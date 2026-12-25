use crate::{ColorSet, ManaColor, ManaCostExpr, ManaKind, ManaSymbol};

pub(crate) fn colors_from_cost(cost: &ManaCostExpr) -> ColorSet {
    let mut result = ColorSet::default();
    for symbol in &cost.symbols {
        match symbol {
            ManaSymbol::Kind(kind)
            | ManaSymbol::Phyrexian(kind)
            | ManaSymbol::GenericHybrid(_, kind) => insert_kind(&mut result, *kind),
            ManaSymbol::Hybrid(left, right) | ManaSymbol::PhyrexianHybrid(left, right) => {
                insert_kind(&mut result, *left);
                insert_kind(&mut result, *right);
            }
            ManaSymbol::Generic(_) | ManaSymbol::Variable | ManaSymbol::Snow => {}
        }
    }
    result
}

pub(super) fn insert_kind(colors: &mut ColorSet, kind: ManaKind) {
    let color = match kind {
        ManaKind::White => Some(ManaColor::White),
        ManaKind::Blue => Some(ManaColor::Blue),
        ManaKind::Black => Some(ManaColor::Black),
        ManaKind::Red => Some(ManaColor::Red),
        ManaKind::Green => Some(ManaColor::Green),
        ManaKind::Colorless => None,
    };
    if let Some(color) = color {
        colors.insert(color);
    }
}
