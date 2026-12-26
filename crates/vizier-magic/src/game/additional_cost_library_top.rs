//! A cost that mills or exiles cards from the top of the payer's library. The
//! payer chooses nothing, and the cards move in one batch (CR 601.2h). The
//! cards are read after the mana and the other parts of the payment, so the
//! batch is planned last.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AdditionalCostDefinition, LibraryTopDestination};
use vizier_core::{ObjectId, PlayerId};

use super::super::in_flight::InFlightSubject;
use super::super::payment::ManaSourcePaymentPlan;
use super::super::{EngineFault, MagicEngine, query::RulesQuery};
use crate::state::{ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneKind};

/// Whether the library holds the cards that the cost takes (CR 118.3 and
/// 701.17b).
pub(super) fn payable(engine: &MagicEngine, player: PlayerId, count: u16) -> bool {
    let held = match engine.cost_query_hidden_library(player) {
        Some(Some(hidden)) => u64::from(hidden),
        Some(None) => u64::try_from(
            engine
                .objects_in(engine.location(ZoneKind::Library, Some(player)))
                .len(),
        )
        .unwrap_or(u64::MAX),
        None => return false,
    };
    count > 0 && held >= u64::from(count)
}

/// The cards that the subject's cost takes from the top, and where they go.
fn moved(engine: &MagicEngine, subject: InFlightSubject) -> Option<(usize, LibraryTopDestination)> {
    if !matches!(subject, InFlightSubject::ActivatedAbility(_)) {
        return None;
    }
    engine.ability_for_subject(subject).and_then(|ability| {
        ability.additional_costs.iter().find_map(|cost| {
            if let AdditionalCostDefinition::MoveLibraryTop { count, destination } = cost {
                Some((usize::from(*count), *destination))
            } else {
                None
            }
        })
    })
}

/// The payer and the library that the cost of the payment in flight leaves,
/// when that cost takes cards from the top (CR 601.2h). The cost names no
/// card, so a payer knows this without seeing one.
pub(in crate::game) fn library_after_cost(
    engine: &MagicEngine,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let cursor = engine.in_flight.as_ref()?;
    let (count, destination) = moved(engine, cursor.subject)?;
    let player = cursor.decision_player;
    let library = engine.objects_in(engine.location(ZoneKind::Library, Some(player)));
    // The payer needs the printed number; a replaced mill takes the rest of
    // a smaller library (rule 701.17b).
    library.len().checked_sub(count)?;
    let taken = taken(engine.rules_query(), player, count, destination).ok()?;
    let kept = library.get(..library.len().saturating_sub(taken))?;
    Some((player, kept.to_vec()))
}

/// The cards that the part takes: a mill asks the rules that replace its
/// number (rule 701.17a), and an exile does not.
fn taken(
    query: RulesQuery<'_>,
    player: PlayerId,
    count: usize,
    destination: LibraryTopDestination,
) -> Result<usize, EngineFault> {
    match destination {
        LibraryTopDestination::Graveyard => {
            crate::game::counted_replacement::milled_cards(query, player, count)
        }
        LibraryTopDestination::Exile => Ok(count),
    }
}

/// Append the batch of each library-top part of an activation cost. It takes
/// the top of the library once, whatever the size of the library.
pub(in crate::game) fn append(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    sources: &mut ManaSourcePaymentPlan,
) -> Result<(), EngineFault> {
    let Some((count, destination)) = moved(engine, subject) else {
        return Ok(());
    };
    // A payment preview that does not know the library's cards moves none of
    // them. Their number decides whether the cost can be paid, and the
    // payment that the match runs takes them.
    if engine
        .cost_query_hidden_library(player)
        .ok_or(EngineFault::InvalidInFlightChoices)?
        .is_some()
    {
        return if payable(engine, player, u16::try_from(count).unwrap_or(u16::MAX)) {
            Ok(())
        } else {
            Err(EngineFault::InvalidInFlightChoices)
        };
    }
    let library = engine.post_mana_cards(player, sources, ZoneKind::Library)?;
    if library.cards.len() < count {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let query = engine.query_environment().query(&library.state);
    let taken = taken(query, player, count, destination)?;
    let mut batch = Vec::with_capacity(count);
    for &object in library.cards.iter().rev().take(taken) {
        let owner = query.owner(object).ok_or(EngineFault::AbilityDefinition)?;
        let zone = match destination {
            LibraryTopDestination::Exile => query.location(ZoneKind::Exile, None),
            LibraryTopDestination::Graveyard => query.location(ZoneKind::Graveyard, Some(owner)),
        };
        batch.push(match destination {
            LibraryTopDestination::Graveyard => {
                crate::game::zone_move::mill_request(object, query.address().game, zone)
            }
            LibraryTopDestination::Exile => ZoneChangeRequest::move_to(
                object,
                query.address().game,
                zone,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            ),
        });
    }
    sources.zone_change_batches.push(batch);
    Ok(())
}
