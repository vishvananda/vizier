//! Expand Decayed into the ordinary blocking rule and delayed attack trigger.

use oracle_ir_grammar::model::ir;

use super::{Lowered, without_presentation};

pub(super) fn lower(ability: &ir::Ability) -> Option<[Lowered; 2]> {
    matches!(
        without_presentation(ability),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Decayed,
            cost: None,
            amount: None,
            filter: None,
        }
    )
    .then(|| {
        [
            (
                crate::compiler_triggers::source_attacks_schedule_sacrifice(),
                "keyword.decayed",
                "keyword.decayed",
            ),
            crate::compiler_static::source_cant_block(),
        ]
    })
}
