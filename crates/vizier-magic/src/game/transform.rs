use vizier_content_magic::{FaceDefId, Layout};

use super::{EngineFault, query::RulesQuery};
use crate::state::{FaceOrientation, MagicEventKind, ObjectRole, TargetRef};

pub(super) fn push_mutation(
    query: RulesQuery<'_>,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let object = super::object_target(target)?;
    let Some(state) = query.object(object) else {
        return Ok(());
    };
    if !matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        || super::object_change::prohibited(query, object, vizier_rules::ObjectChange::Transform)
    {
        return Ok(());
    }
    let Some(card) = state.representation.card_like() else {
        return Ok(());
    };
    if card.face.face_down.is_some() {
        return Ok(());
    }
    if let crate::state::CardSubstrate::Token { definition, .. } = &card.substrate {
        if crate::state::token_has_two_faces(card, query.pack.catalog())
            && turns_to_a_permanent(query, card, *definition)
        {
            let before = card.face.clone();
            let mut after = before.clone();
            let transformed = before.orientation == FaceOrientation::Normal;
            after.face = FaceDefId::from_index(u32::from(transformed));
            after.orientation = if transformed {
                FaceOrientation::Transformed
            } else {
                FaceOrientation::Normal
            };
            super::transform_guard::stamp(query, object, mutations)?;
            mutations.push(MagicEventKind::FaceStateChanged {
                object,
                before,
                after,
            });
        }
        return Ok(());
    }
    let Some(definition) = card
        .card_definition()
        .and_then(|id| query.pack.catalog().card(id))
    else {
        return Ok(());
    };
    // A modal double-faced card transforms too (rules 701.27a and 712.9).
    if !matches!(definition.layout, Layout::Transform | Layout::ModalDfc) {
        return Ok(());
    }
    let current = query
        .current_characteristics_shared(object)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    if query
        .pack
        .bound_keywords
        .iter()
        .flatten()
        .any(|keyword| current.keywords.contains(keyword))
    {
        return Ok(());
    }
    let before = card.face.clone();
    let mut after = before.clone();
    let Some((face, orientation)) = next_face(&definition.faces, before.face) else {
        return Ok(());
    };
    // Nothing turns to an instant or sorcery face (rules 701.27d and 712.10).
    if !query.pack.is_permanent_face(face) {
        return Ok(());
    }
    after.face = face;
    after.orientation = orientation;
    super::transform_guard::stamp(query, object, mutations)?;
    mutations.push(MagicEventKind::FaceStateChanged {
        object,
        before,
        after,
    });
    Ok(())
}

/// Nothing turns to an instant or sorcery face (rule 712.10). A face that the
/// token's definition states is a permanent.
fn turns_to_a_permanent(
    query: RulesQuery<'_>,
    card: &crate::state::CardLikeRepresentation,
    definition: vizier_content_magic::TokenDefId,
) -> bool {
    let other = card
        .copy
        .as_ref()
        .and_then(|copy| copy.other_face.as_deref());
    match other {
        Some(values) => query.pack.has_permanent_type(&values.type_line),
        None => query
            .pack
            .catalog()
            .token(definition)
            .is_some_and(|token| token.transform_into.is_some()),
    }
}

fn next_face(faces: &[FaceDefId], current: FaceDefId) -> Option<(FaceDefId, FaceOrientation)> {
    let [front, back] = faces else {
        return None;
    };
    if current == *front {
        Some((*back, FaceOrientation::Transformed))
    } else if current == *back {
        Some((*front, FaceOrientation::Normal))
    } else {
        None
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::{FaceOrientation, next_face};
    use vizier_core::DenseId;

    pub(crate) fn assert_face_pair() {
        let front = DenseId::from_index(0);
        let back = DenseId::from_index(1);
        let unrelated = DenseId::from_index(2);
        assert_eq!(
            next_face(&[front, back], front),
            Some((back, FaceOrientation::Transformed))
        );
        assert_eq!(
            next_face(&[front, back], back),
            Some((front, FaceOrientation::Normal))
        );
        assert_eq!(next_face(&[front, back], unrelated), None);
        assert_eq!(next_face(&[front], front), None);
    }
}
