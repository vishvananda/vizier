//! Settle counter/keyword replacements before the battlefield zone batch.
use crate::state::{CounterKindId, DesignationState, GameInt};
use crate::{CardPack, game::EngineFault};
use std::collections::BTreeMap;
use vizier_content_magic::AbilityDefId;
pub(super) fn apply(
    pack: &CardPack,
    abilities: &[AbilityDefId],
    riot_instances: u32,
    designations: &mut Vec<DesignationState>,
    counters: &mut BTreeMap<CounterKindId, GameInt>,
    escaped: bool,
) -> Result<(), EngineFault> {
    crate::game::entry_counter_choice::apply_for_entry(
        pack,
        abilities,
        riot_instances,
        designations,
        counters,
        escaped,
    )?;
    crate::game::riot::apply_entry(riot_instances, designations, counters)?;
    crate::game::unleash::apply_entry(designations, counters)?;
    crate::game::tribute::apply_entry(pack, abilities, designations, counters)
}
