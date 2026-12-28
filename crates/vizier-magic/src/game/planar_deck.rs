//! Instructions on cards that a resolving ability holds in a planar deck
//! (rules 701.31 and 901.3): planeswalk to them, or move them to an end of
//! their deck. Work is linear in the named cards and the face-up planes.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::query::RulesQuery;
use super::variant_deck;
use crate::state::{
    LibraryEdit, LibraryEnd, LibraryReorder, ObjectReference, ReorderedDeck, ZoneChangeRequest,
};

pub(in crate::game) use vizier_magic_evaluator::payloads::PlanarDeckAct;

/// Performs `act` on the cards of the deck of `player` that are still there.
pub(in crate::game) fn perform(
    query: RulesQuery<'_>,
    player: PlayerId,
    cards: &[ObjectReference],
    act: PlanarDeckAct,
    requests: &mut Vec<ZoneChangeRequest>,
    edits: &mut Vec<LibraryEdit>,
) -> Result<(), EngineFault> {
    let cards = cards
        .iter()
        .filter_map(|reference| match reference {
            ObjectReference::Live(card) => Some(*card),
            ObjectReference::LastKnown(_) => None,
        })
        .collect::<Vec<ObjectId>>();
    let (end, random) = match act {
        PlanarDeckAct::Planeswalk | PlanarDeckAct::PlaneswalkAndStay => {
            let leave = act == PlanarDeckAct::Planeswalk;
            variant_deck::planeswalk_to(query, player, &cards, leave, requests)?;
            return Ok(());
        }
        PlanarDeckAct::Top => (LibraryEnd::Top, false),
        PlanarDeckAct::Bottom => (LibraryEnd::Bottom, false),
        PlanarDeckAct::BottomAtRandom => (LibraryEnd::Bottom, true),
    };
    if !cards.is_empty() {
        edits.push(LibraryEdit::Reorder(LibraryReorder {
            player,
            objects: cards,
            end,
            random,
            deck: ReorderedDeck::Planar,
        }));
    }
    Ok(())
}
