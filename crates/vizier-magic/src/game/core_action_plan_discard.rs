use super::CoreActionSink;
use crate::game::{EngineFault, MagicEngine};
use crate::state::ObjectReference;

pub(super) fn plan(
    engine: &MagicEngine,
    object: &ObjectReference,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    if let Some(request) = crate::game::discard_replacement::request(engine, object)? {
        sink.requests.push(request);
    }
    Ok(())
}
