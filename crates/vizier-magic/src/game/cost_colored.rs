//! Reductions of the colored mana in a cost (rules 118.7b and 118.7c).

use vizier_content_magic::{ColoredCostReduction, ManaColor};
use vizier_engine::cost::CostAdjustment;

use crate::state::{Color, GameInt, ManaRequirement, RulesSource};

/// Apply every colored reduction of one cost, after the increases and before
/// the generic reductions. The player chooses the order (rule 601.2f), so the
/// reductions that cannot take generic mana go first. The work is linear in
/// the reductions times the requirements.
pub(super) fn apply(
    requirements: &mut Vec<ManaRequirement>,
    reductions: &[(RulesSource, ColoredCostReduction)],
) -> Vec<CostAdjustment<RulesSource>> {
    let ordered = reductions
        .iter()
        .filter(|(_, reduction)| !reduction.spills_into_generic)
        .chain(
            reductions
                .iter()
                .filter(|(_, reduction)| reduction.spills_into_generic),
        );
    let mut applied = Vec::new();
    for (source, reduction) in ordered {
        let amount = reduce(requirements, *reduction);
        if amount > GameInt::ZERO {
            applied.push(CostAdjustment {
                source: source.clone(),
                amount,
            });
        }
    }
    requirements.retain(|requirement| {
        vizier_engine::cost::ResourceRequirement::amount(requirement) > GameInt::ZERO
    });
    applied
}

/// Remove the units of one reduction and report how many mana it removed.
fn reduce(requirements: &mut [ManaRequirement], reduction: ColoredCostReduction) -> GameInt {
    let mut remaining = reduction.units.map(i64::from);
    let before = remaining.iter().sum::<i64>();
    // A color takes its own mana first, which keeps each hybrid symbol open
    // for the other colors.
    for (place, color) in ColoredCostReduction::COLORS.into_iter().enumerate() {
        let color = runtime(color);
        for requirement in requirements.iter_mut() {
            if let ManaRequirement::Colored(required, amount) = requirement
                && *required == color
            {
                take(&mut remaining[place], amount);
            }
        }
    }
    // The player chooses the half of a hybrid symbol (rule 601.2b). A symbol
    // whose other half no later color can take is chosen first.
    for other_half_wanted in [false, true] {
        for (place, color) in ColoredCostReduction::COLORS.into_iter().enumerate() {
            let color = runtime(color);
            for requirement in requirements.iter_mut() {
                let ManaRequirement::Hybrid(first, second, amount) = requirement else {
                    continue;
                };
                let other = if *first == color {
                    *second
                } else if *second == color {
                    *first
                } else {
                    continue;
                };
                let wanted = ColoredCostReduction::COLORS
                    .into_iter()
                    .zip(remaining)
                    .any(|(color, left)| left > 0 && runtime(color) == other);
                if wanted == other_half_wanted {
                    take(&mut remaining[place], amount);
                }
            }
        }
    }
    let mut left = remaining.iter().sum::<i64>();
    if reduction.spills_into_generic {
        for requirement in requirements.iter_mut() {
            if let ManaRequirement::Generic(amount) = requirement {
                take(&mut left, amount);
            }
        }
    }
    GameInt::new(before - left)
}

fn take(remaining: &mut i64, amount: &mut GameInt) {
    let taken = (*remaining).min(amount.get()).max(0);
    *remaining -= taken;
    *amount = GameInt::new(amount.get() - taken);
}

const fn runtime(color: ManaColor) -> Color {
    match color {
        ManaColor::White => Color::White,
        ManaColor::Blue => Color::Blue,
        ManaColor::Black => Color::Black,
        ManaColor::Red => Color::Red,
        ManaColor::Green => Color::Green,
        ManaColor::Colorless => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::reduce;
    use crate::state::{Color, GameInt, ManaRequirement};
    use vizier_content_magic::ColoredCostReduction;

    fn remaining(
        mut requirements: Vec<ManaRequirement>,
        units: [u8; 5],
        spills_into_generic: bool,
    ) -> (i64, Vec<ManaRequirement>) {
        let reduction = ColoredCostReduction {
            units,
            spills_into_generic,
        };
        let removed = reduce(&mut requirements, reduction);
        requirements.retain(|requirement| {
            vizier_engine::cost::ResourceRequirement::amount(requirement) > GameInt::ZERO
        });
        (removed.get(), requirements)
    }

    #[test]
    fn a_unit_that_the_cost_cannot_take_reduces_generic_mana_only_if_it_spills() {
        // Rules 118.7b and 118.7c: {W}{B} off {2}{W}.
        let cost = || {
            vec![
                ManaRequirement::Generic(GameInt::new(2)),
                ManaRequirement::Colored(Color::White, GameInt::new(1)),
            ]
        };
        assert_eq!(
            remaining(cost(), [1, 0, 1, 0, 0], false),
            (1, vec![ManaRequirement::Generic(GameInt::new(2))])
        );
        assert_eq!(
            remaining(cost(), [1, 0, 1, 0, 0], true),
            (2, vec![ManaRequirement::Generic(GameInt::new(1))])
        );
    }

    #[test]
    fn each_color_takes_the_hybrid_symbol_that_the_other_colors_leave() {
        // {W/U}{W/B} less {W}{U}: white takes {W/B}, so blue can take {W/U}.
        let cost = vec![
            ManaRequirement::Hybrid(Color::White, Color::Blue, GameInt::new(1)),
            ManaRequirement::Hybrid(Color::White, Color::Black, GameInt::new(1)),
        ];
        assert_eq!(remaining(cost, [1, 1, 0, 0, 0], false), (2, Vec::new()));
    }
}
