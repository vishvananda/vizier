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
