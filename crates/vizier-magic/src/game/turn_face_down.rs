//! A permanent that an effect turns face down (rule 708.2a). It takes the
//! plain 2/2 face-down characteristics, which no cast and no exile names.

use vizier_content_magic::Layout;

use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{
    CardLikeRepresentation, CardSubstrate, ComponentArrangement, MagicEventKind, ObjectRole,
    RuleTag, TargetRef,
};

/// The face-down rule of a permanent that an effect turned face down.
pub(super) const TURNED_FACE_DOWN: RuleTag = RuleTag(63);

/// A face-down permanent can't be turned face down (rule 708.2b), and a
/// double-faced or melded permanent can't either (rules 712.16 and 730.2j).
pub(super) fn plan(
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
    if card.face.face_down.is_some() || double_faced(query, card) {
        return Ok(());
    }
    let before = card.face.clone();
    let mut after = before.clone();
    after.face_down = Some(TURNED_FACE_DOWN);
    mutations.push(MagicEventKind::FaceStateChanged {
        object,
        before,
        after,
    });
    Ok(())
}

fn double_faced(query: RulesQuery<'_>, card: &CardLikeRepresentation) -> bool {
    let definition = match &card.substrate {
        CardSubstrate::Opaque { .. } => return false,
        CardSubstrate::Token { definition, .. } => {
            return query
                .pack
                .catalog()
                .token(*definition)
                .is_some_and(|token| token.transform_into.is_some());
        }
        CardSubstrate::Components {
            definition,
            arrangement,
            ..
        } => match arrangement {
            ComponentArrangement::Melded { .. } => return true,
            ComponentArrangement::Mutated { parts, .. } => {
                return parts.iter().any(|part| double_faced(query, part));
            }
            ComponentArrangement::Single { .. } | ComponentArrangement::Merged { .. } => definition,
        },
        CardSubstrate::Virtual { definition, .. } => definition,
    };
    query.pack.catalog().card(*definition).is_some_and(|card| {
        matches!(
            card.layout,
            Layout::Transform | Layout::ModalDfc | Layout::Meld | Layout::DoubleFacedToken
        )
    })
}
