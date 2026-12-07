//! Dynamic self reductions feed the existing shared cost adjustment procedure.
use super::MagicEngine;
use vizier_content_magic::StaticGenericCostModification;
use vizier_core::PlayerId;

pub(super) fn modification(
    engine: &MagicEngine,
    generic: u32,
    caster: PlayerId,
) -> Option<StaticGenericCostModification> {
    let colors = crate::state::vivid_colors_for_player(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        engine.rules_query().active_game().id,
        caster,
    )
    .ok()?;
    Some(StaticGenericCostModification::Reduce {
        amount: generic.checked_mul(colors.bits().count_ones())?,
        minimum_total_mana: 0,
    })
}
