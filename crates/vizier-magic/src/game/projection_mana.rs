use crate::state::ManaKind;
use crate::{VisibleMana, VisibleManaRequirement};

pub(in crate::game) fn project_mana(
    units: &[crate::state::ManaUnit],
    unlimited: bool,
) -> VisibleMana {
    let mut result = VisibleMana {
        unlimited,
        ..VisibleMana::default()
    };
    for unit in units {
        let value = match unit.kind {
            ManaKind::White => &mut result.white,
            ManaKind::Blue => &mut result.blue,
            ManaKind::Black => &mut result.black,
            ManaKind::Red => &mut result.red,
            ManaKind::Green => &mut result.green,
            ManaKind::Colorless => &mut result.colorless,
        };
        *value = value.checked_add(unit.amount.get()).expect("mana total");
    }
    result
}

pub(in crate::game) fn project_requirement(
    value: &crate::state::ManaRequirement,
) -> VisibleManaRequirement {
    use crate::VisibleManaRequirementKind as Kind;
    use crate::state::{Color, ManaRequirement};
    let (kind, amount) = match value {
        ManaRequirement::Generic(amount) => (Kind::Generic, amount.get()),
        ManaRequirement::Colored(color, amount) => (
            match color {
                Color::White => Kind::White,
                Color::Blue => Kind::Blue,
                Color::Black => Kind::Black,
                Color::Red => Kind::Red,
                Color::Green => Kind::Green,
            },
            amount.get(),
        ),
        ManaRequirement::Hybrid(first, second, amount) => {
            (Kind::from_hybrid_colors(*first, *second), amount.get())
        }
        ManaRequirement::Colorless(amount) => (Kind::Colorless, amount.get()),
        ManaRequirement::Snow(amount) => (Kind::Snow, amount.get()),
    };
    VisibleManaRequirement { kind, amount }
}

/// The label of an offer to add one mana of `value`, without an allocation
/// for each of the lands of a wide board.
pub(in crate::game) const fn mana_add_label(value: ManaKind) -> &'static str {
    match value {
        ManaKind::White => "Add {W}",
        ManaKind::Blue => "Add {U}",
        ManaKind::Black => "Add {B}",
        ManaKind::Red => "Add {R}",
        ManaKind::Green => "Add {G}",
        ManaKind::Colorless => "Add {C}",
    }
}

/// "Add {R}{R}{G}": each mana of a combination of colors.
pub(in crate::game) fn combination_label(value: crate::state::ManaCombination) -> String {
    value
        .parts()
        .fold("Add ".to_owned(), |mut label, (kind, amount)| {
            for _ in 0..amount {
                label.push_str(mana_label(kind));
            }
            label
        })
}

const fn mana_label(value: ManaKind) -> &'static str {
    match value {
        ManaKind::White => "{W}",
        ManaKind::Blue => "{U}",
        ManaKind::Black => "{B}",
        ManaKind::Red => "{R}",
        ManaKind::Green => "{G}",
        ManaKind::Colorless => "{C}",
    }
}

/// Keep small outputs readable as pips and large outputs bounded as a count.
pub(super) fn mana_output_label(kind: ManaKind, amount: i64) -> String {
    let symbol = mana_label(kind);
    match amount {
        1..=6 => symbol.repeat(usize::try_from(amount).expect("bounded mana amount")),
        _ => format!("{amount} × {symbol}"),
    }
}
