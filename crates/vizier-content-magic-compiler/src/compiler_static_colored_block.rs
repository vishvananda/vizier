use crate::{BlockPowerRestriction, ManaColor};
use vizier_rules::{Program, RestrictionKind};

fn static_colored_block_power_restriction_program(minimum_power: i64, color: ManaColor) -> Program {
    crate::compiler_effects::constant_restriction_program(
        vec![minimum_power, i64::from(color.runtime_bit())],
        RestrictionKind::CantBlockAttackerColorPowerAtLeast,
    )
}

pub(crate) fn lower_block_power_restriction(restriction: &BlockPowerRestriction) -> Program {
    match restriction {
        BlockPowerRestriction::MinimumPower(minimum) => {
            super::static_block_power_restriction_program(*minimum)
        }
        BlockPowerRestriction::MinimumPowerForColor {
            minimum_power,
            color,
        } => static_colored_block_power_restriction_program(*minimum_power, *color),
        BlockPowerRestriction::MinimumPowerUnlessPaid {
            minimum_power,
            generic_cost,
        } => {
            super::static_block_power_restriction_unless_paid_program(*minimum_power, *generic_cost)
        }
        BlockPowerRestriction::Any => super::static_cant_block_program(),
    }
}

#[cfg(test)]
pub(crate) fn assert_colored_block_power_support() {
    let card = crate::compiler_activated_tests::compile_activation_fixture(
        "This creature can't block white creatures with power 2 or greater.",
        "Creature — Goblin",
    );
    let ability = &card.abilities[0];
    assert!(crate::catalog_builder::display::is_node_lowered(ability));
    assert_eq!(
        vizier_content_magic::decode_static_restriction(&ability.program),
        Ok(
            vizier_content_magic::StaticRestriction::CantBlockAttackerColorPowerAtLeast {
                color: ManaColor::White,
                minimum_power: 2,
            }
        )
    );
}
