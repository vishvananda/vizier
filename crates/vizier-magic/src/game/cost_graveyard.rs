//! Magic's graveyard/type hook feeds the shared aggregation and cost owners.
use super::{MagicEngine, evaluator::RuntimeQueries};
use crate::state::{ObjectReference, ObjectRole, ZoneKind};
use vizier_content_magic::{PermanentType, StaticGenericCostModification};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn modification(
    engine: &MagicEngine,
    generic: u32,
    caster: PlayerId,
    source: ObjectId,
) -> Option<StaticGenericCostModification> {
    let query = engine.rules_query();
    let objects = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(caster)));
    let count = vizier_engine::query_aggregate::integer(
        objects,
        None,
        vizier_engine::query_aggregate::Reduction::Sum,
        |id| {
            // Quotes retain the original object until the casting transaction
            // commits. It has left its graveyard for cost calculation (601.2a,f).
            if *id == source {
                return Ok(None);
            }
            let object = engine.state.objects().get(*id).ok_or(())?;
            if !matches!(object.role, ObjectRole::ZoneCard) {
                return Ok(None);
            }
            RuntimeQueries::object_has_permanent_type(
                &query,
                &ObjectReference::Live(*id),
                PermanentType::Creature,
            )
            .map(|matches| matches.then_some(1))
            .ok_or(())
        },
    )
    .ok()?;
    Some(StaticGenericCostModification::Reduce {
        amount: generic.checked_mul(u32::try_from(count).ok()?)?,
        minimum_total_mana: 0,
    })
}

#[cfg(test)]
#[path = "cost_graveyard_tests.rs"]
pub(crate) mod tests;
