//! Awaken's permanent land transformation composes the counter and layer owners.
use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::{EngineFault, MagicEngine};
use crate::state::TargetRef;

pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
    target: &TargetRef,
    amount: u16,
) -> Result<(), EngineFault> {
    let TargetRef::Object(object) = target else {
        return Ok(());
    };
    // An earlier instruction of the spell can move the land (rule 609.3).
    if engine.state.objects().get(*object).is_none() {
        return Ok(());
    }
    // CR 702.113a orders counters before the land becomes a creature.
    super::earthbend::add_counters(engine, target, i64::from(amount), sink.mutations)?;
    super::land_animation::plan(engine, source, sink, *object, Some("Elemental"))
}

#[cfg(test)]
#[path = "awaken_tests.rs"]
pub(crate) mod tests;
