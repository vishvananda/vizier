//! Recipient-permitted identity of the object currently resolving on the stack.

use super::{Closure, SemanticResolvingReference, SimulationError};

pub(super) fn export(
    closure: &mut Closure<'_>,
) -> Result<Option<SemanticResolvingReference>, SimulationError> {
    let resolving = closure.engine.active_flow().stack.resolving.clone();
    resolving
        .as_ref()
        .map(|reference| {
            Ok(match closure.ability(reference)? {
                Some(handle) => SemanticResolvingReference::Ability(handle),
                None => SemanticResolvingReference::Object(closure.reference(reference)?),
            })
        })
        .transpose()
}

/// What the resolving object keeps from the start of its resolution.
pub(super) struct Start {
    pub since: Option<super::super::SemanticTimestamp>,
    pub draw_floor: Option<u32>,
    pub illegal_slots: Vec<u32>,
}

pub(super) fn start(
    engine: &crate::MagicEngine,
    history: &mut super::super::semantic_history::History,
) -> Result<Start, SimulationError> {
    let stack = &engine.active_flow().stack;
    Ok(Start {
        since: stack
            .resolving_since
            .map(|time| history.timestamp(time))
            .transpose()?,
        draw_floor: stack.resolving_draw_floor,
        illegal_slots: stack.illegal_slots.clone(),
    })
}
