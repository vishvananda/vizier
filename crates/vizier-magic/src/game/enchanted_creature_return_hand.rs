//! Replace a controlled enchanted creature's death with a move to its owner's hand.

use crate::game::{EngineFault, query::RulesQuery};
use crate::state::{MagicState, ZoneKind};
use vizier_content_magic::StaticRestriction;
use vizier_core::ObjectId;

pub(super) fn matching_sources(
    query: RulesQuery<'_>,
    state: &MagicState,
    target: ObjectId,
) -> Result<Vec<ObjectId>, EngineFault> {
    let Some(creature) = query.pack.creature_type() else {
        return Ok(Vec::new());
    };
    let characteristics = query
        .current_characteristics_shared(target)
        .map_err(|_| EngineFault::Characteristics)?;
    if !characteristics.type_line.card_types.contains(&creature)
        || !crate::state::characteristics::is_enchanted_by_any_aura(
            state,
            query.pack.catalog(),
            query.characteristic_rules,
            target,
        )
        .map_err(|_| EngineFault::Characteristics)?
    {
        return Ok(Vec::new());
    }
    let Some(controller) = characteristics.controller else {
        return Ok(Vec::new());
    };
    let mut sources = Vec::new();
    for &source in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
        if super::loss::source_has_restriction(
            query,
            source,
            controller,
            &StaticRestriction::EnchantedCreatureWouldDieReturnToHand,
        )? {
            sources.push(source);
        }
    }
    Ok(sources)
}
