//! Turn an existing permanent face down with the characteristics specified
//! by the effect (rule 708.2a). The object, counters and cast history survive.

use vizier_content_magic::Layout;

use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{
    CardLikeRepresentation, CardSubstrate, ComponentArrangement, MagicEventKind, ObjectRole,
    TargetRef,
};

/// The face-down rule of a permanent that an effect turned face down.
pub(super) use vizier_magic_evaluator::payloads::TURNED_FACE_DOWN;

/// A face-down permanent can't be turned face down (rule 708.2b), and a
/// double-faced or melded permanent can't either (rules 712.16 and 730.2j).
pub(super) fn plan(
    query: RulesQuery<'_>,
    target: &TargetRef,
    profile: vizier_rules::FaceDownCreature,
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
    after.face_down = Some(vizier_magic_evaluator::payloads::face_down_creature_rule(
        profile,
    ));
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
        CardSubstrate::Token { .. } => {
            return crate::state::token_has_two_faces(card, query.pack.catalog());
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
