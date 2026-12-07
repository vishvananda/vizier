//! Library source occurrences require a public static permission, never a hand alias.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{CardPack, MagicView, PlayerViewError, SemanticReferenceGraph, VisibleActionKind};

pub(super) fn validate(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
) -> Result<(), PlayerViewError> {
    let wrong = || PlayerViewError::InconsistentFact("offer.library_source");
    graph.validate_library_cast_sources().map_err(|_| wrong())?;
    graph
        .validate_library_permissions(pack)
        .map_err(|_| wrong())?;
    for source in &graph.library_cast_sources {
        let offered = |kind| {
            view.actions
                .iter()
                .any(|offer| offer.kind == kind && offer.source == Some(source.handle.0))
        };
        if source.front != offered(VisibleActionKind::CastSpell)
            || source.back != offered(VisibleActionKind::PlayBackFace)
            || !graph.library_cast_definition_allowed(pack, source.owner, None, false)
        {
            return Err(wrong());
        }
    }
    for card in graph
        .visible_library
        .iter()
        .chain(graph.revealed_draw.iter())
        .chain(&graph.prior_revealed_draws)
    {
        for offer in view
            .actions
            .iter()
            .filter(|offer| offer.source == Some(card.handle.0))
        {
            let (back, land) = match offer.kind {
                VisibleActionKind::CastSpell => (false, false),
                VisibleActionKind::PlayBackFace => (
                    true,
                    pack.cast_back_face(card.definition)
                        .is_some_and(|face| pack.is_land_face(face)),
                ),
                VisibleActionKind::PlayLand => (false, true),
                VisibleActionKind::PlayFirst
                | VisibleActionKind::DrawFirst
                | VisibleActionKind::KeepOpeningHand
                | VisibleActionKind::Mulligan
                | VisibleActionKind::ActivateManaAbility
                | VisibleActionKind::ActivateAbility
                | VisibleActionKind::TakeSpecialAction
                | VisibleActionKind::PassPriority
                | VisibleActionKind::DeclareAttackers
                | VisibleActionKind::DeclareBlockers
                | VisibleActionKind::AssignCombatDamage
                | VisibleActionKind::Concede => return Err(wrong()),
            };
            if card.owner != view.viewer
                || card.depth != 0
                || !(if land {
                    graph.library_land_definition_allowed(pack, card.owner, card.definition, back)
                } else {
                    graph.library_cast_definition_allowed(
                        pack,
                        card.owner,
                        Some(card.definition),
                        back,
                    )
                })
            {
                return Err(wrong());
            }
        }
    }
    Ok(())
}
