//! Magic's attack keyword delegates to the existing mandatory batch sacrifice owner.
use super::{EngineFault, MagicEngine, forced_sacrifice::SacrificeInstruction};
use crate::state::StackAbilityState;

pub(super) fn instruction(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Result<Option<SacrificeInstruction>, EngineFault> {
    let catalog = engine.pack.catalog();
    let definition = catalog
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let Some(amount) = vizier_content_magic::annihilator_amount(catalog, definition) else {
        return Ok(None);
    };
    let sacrifice = definition
        .resolution_sacrifice
        .as_ref()
        .ok_or(EngineFault::AbilityDefinition)?;
    let player = super::trigger_reference::resolution_trigger_player(
        engine.rules_query(),
        ability,
        sacrifice.controller,
    )
    .ok_or(EngineFault::TriggerPlayer)?;
    let candidates = engine
        .rules_query()
        .resolution_sacrifice_candidates(ability, sacrifice)
        .ok_or(EngineFault::TriggerPlayer)?;
    Ok(Some(SacrificeInstruction::mandatory(
        player, candidates, amount,
    )))
}
