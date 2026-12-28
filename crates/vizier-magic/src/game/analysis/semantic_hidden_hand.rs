//! Card-only positions in a hand with temporarily present non-card objects.
use crate::MagicEngine;
use crate::state::ZoneKind;
use vizier_core::{ObjectId, PlayerId};

/// One pass in hand order; copies and tokens await the next state-based check.
pub(super) fn cards(engine: &MagicEngine, owner: PlayerId) -> impl Iterator<Item = ObjectId> + '_ {
    engine
        .objects_in(engine.location(ZoneKind::Hand, Some(owner)))
        .iter()
        .copied()
        .filter(|object| {
            engine
                .rules_query()
                .object(*object)
                .is_some_and(|state| !state.is_token())
        })
}
