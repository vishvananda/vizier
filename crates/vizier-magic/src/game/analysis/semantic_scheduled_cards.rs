//! Export the face-down exile occurrence without its private library predecessor.
use std::borrow::Cow;

use crate::state::{EffectKind, EffectState};
use crate::{MagicEngine, SimulationError};

pub(super) fn project<'a>(
    engine: &MagicEngine,
    effect: Cow<'a, EffectState>,
) -> Result<Cow<'a, EffectState>, SimulationError> {
    let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
        return Ok(effect);
    };
    if !vizier_content_magic::scheduled_face_down_return(
        engine.pack.catalog(),
        effect.program,
        delayed.ability,
    ) {
        return Ok(effect);
    }
    let captured =
        crate::game::schedule::exile_receipt::retained(engine.rules_query(), &effect.captured)
            .map_err(|_| SimulationError::InvalidObservation)?;
    let mut result = effect.into_owned();
    result.captured = captured;
    Ok(Cow::Owned(result))
}
