//! Lowering for Island mana triggers whose bonus depends on snow status.

use crate::ManaColor;
use vizier_rules::Program;

pub(crate) fn program(color: ManaColor, normal_amount: u32, snow_amount: u32) -> Program {
    vizier_content_magic::SnowManaBonus {
        resource: color as i64,
        normal: normal_amount,
        extra: snow_amount,
    }
    .program()
}
