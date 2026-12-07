//! CR 710.2: an already flipped permanent cannot become unflipped.
use super::{EngineFault, query::RulesQuery};
use crate::state::{FaceOrientation, MagicEventKind, ObjectRole, TargetRef};
use vizier_content_magic::Layout;

pub(super) fn push_mutation(
    query: RulesQuery<'_>,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let object = super::object_target(target)?;
    let Some(state) = query.object(object) else {
        return Ok(());
    };
    if !matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out) {
        return Ok(());
    }
    let Some(card) = state.representation.card_like() else {
        return Ok(());
    };
    if card.face.orientation == FaceOrientation::Flipped {
        return Ok(());
    }
    let before = card.face.clone();
    let mut after = before.clone();
    after.orientation = FaceOrientation::Flipped;
    // Status exists on any permanent. Only a flip layout changes characteristics.
    if let Some(definition) = card
        .card_definition()
        .and_then(|id| query.pack.catalog().card(id))
        && definition.layout == Layout::Flip
        && let [_, flipped] = definition.faces.as_slice()
    {
        after.face = *flipped;
    }
    mutations.push(MagicEventKind::FaceStateChanged {
        object,
        before,
        after,
    });
    Ok(())
}

#[cfg(test)]
#[path = "flip_tests.rs"]
pub(crate) mod tests;
