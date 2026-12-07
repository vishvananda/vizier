//! Selected sacrifices enter the existing zone-change planner as one batch.
use super::{CoreActionSink, CoreActionSource};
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
