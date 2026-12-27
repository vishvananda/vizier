//! Selected sacrifices enter the existing zone-change planner as one batch.
use super::{CoreActionSink, CoreActionSource};
use crate::game::evaluator::ObjectSetZoneChange;
use crate::game::query::RulesQuery;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{ObjectReference, TargetRef};
pub(super) fn sacrifice(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    for object in objects {
        if let ObjectReference::Live(id) = object {
            crate::game::blitz::plan_sacrifice(engine, source, &TargetRef::Object(*id), sink)?;
        }
    }
    Ok(())
}

/// The zone change of a selected object set. A sacrifice asks the engine, so
/// the moves with a sacrifice are planned here.
pub(super) fn change_zones(
    engine: &MagicEngine,
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    (objects, procedure): (&[ObjectReference], ObjectSetZoneChange),
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    if matches!(procedure, ObjectSetZoneChange::SacrificeAndDiscard) {
        sacrifice_and_discard(engine, source, objects, sink)
    } else {
        super::object_set_zone_change::plan(query, source, objects, procedure, sink)
    }
}

/// Each card of the set in a hand is discarded and each permanent of the set
/// is sacrificed. The moves of all players are one event (rule 101.4), so a
/// replacement effect of a permanent that is sacrificed also applies to the
/// discarded cards. One pass over the set.
fn sacrifice_and_discard(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    for object in objects {
        if let ObjectReference::Live(id) = object {
            match crate::game::discard_replacement::request(engine, object)? {
                Some(discard) => sink.requests.push(discard),
                None => crate::game::blitz::plan_sacrifice(
                    engine,
                    source,
                    &TargetRef::Object(*id),
                    sink,
                )?,
            }
        }
    }
    Ok(())
}
