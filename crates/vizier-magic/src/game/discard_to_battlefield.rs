//! "If a spell or ability an opponent controls causes you to discard this
//! card, put it onto the battlefield instead" (rules 614.1a and 614.6). The
//! card reads its own rule in the hand. It is still discarded: only the
//! destination of the move changes. One pass over the requests of a move.
//!
//! A limit: where another replacement would exile the card instead of putting
//! it into the graveyard, the owner chooses one of the two (rule 616.1). A
//! move offers no such choice yet, so the card always enters.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{StaticRestriction, decode_static_restriction};
use vizier_core::PlayerId;

use super::EngineFault;
use super::query::RulesQuery;
use crate::cardpack::CardPack;
use crate::state::{
    CharacteristicRules, DiscardCause, EvaluatedZoneMove, MagicState, TargetRef, ZoneChangeRequest,
    ZoneDestination, ZoneKind, ZoneMoveReason,
};

/// The counters that one entering card has, by their runtime kind.
struct Entry {
    index: usize,
    owner: PlayerId,
    amount: i64,
    counter: i64,
}

pub(super) fn replace_requests<'a>(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    mut requests: std::borrow::Cow<'a, [ZoneChangeRequest]>,
) -> Result<std::borrow::Cow<'a, [ZoneChangeRequest]>, EngineFault> {
    // Most moves of a game discard nothing.
    if !pack.has_discard_to_battlefield()
        || !requests
            .iter()
            .any(|request| request.reason == ZoneMoveReason::Discard(DiscardCause::Effect))
    {
        return Ok(requests);
    }
    let query = RulesQuery::new(state, pack, rules);
    let Some(cause) = super::counter_actor::resolving_controller(query) else {
        return Ok(requests);
    };
    let mut entries = Vec::new();
    for (index, request) in requests.iter().enumerate() {
        if request.reason != ZoneMoveReason::Discard(DiscardCause::Effect) {
            continue;
        }
        let Some(owner) = query.owner(request.object) else {
            continue;
        };
        let to_graveyard = matches!(
            &request.destination,
            ZoneDestination::Move { game, location, .. }
                if *game == state.active_game_id()
                    && *location == query.location(ZoneKind::Graveyard, Some(owner))
        );
        if !to_graveyard
            || !query.players_are_opponents(cause, owner)
            || query
                .object(request.object)
                .is_none_or(|object| object.location != query.location(ZoneKind::Hand, Some(owner)))
        {
            continue;
        }
        if let Some((amount, counter)) = rule(query, request)? {
            entries.push(Entry {
                index,
                owner,
                amount,
                counter,
            });
        }
    }
    if entries.is_empty() {
        return Ok(requests);
    }
    let destination = query.location(ZoneKind::Battlefield, None);
    let moves = entries
        .iter()
        .map(|entry| EvaluatedZoneMove {
            target: TargetRef::Object(requests[entry.index].object),
            destination,
            controller: entry.owner,
            enters_tapped: false,
        })
        .collect();
    let planned = super::zone_move::plan_batch(query, moves)?;
    let requests_mut = requests.to_mut();
    for mut arrival in planned {
        let Some(entry) = entries
            .iter()
            .find(|entry| requests_mut[entry.index].object == arrival.object)
        else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        if entry.amount > 0 {
            super::zone_move_followups::add_entry_counters(
                &mut arrival,
                entry.counter,
                entry.amount,
            )?;
        }
        let reason = requests_mut[entry.index].reason;
        requests_mut[entry.index] = arrival.with_reason(reason);
    }
    Ok(requests)
}

/// The counters of the rule that the discarded card has, if it has one.
fn rule(
    query: RulesQuery<'_>,
    request: &ZoneChangeRequest,
) -> Result<Option<(i64, i64)>, EngineFault> {
    let catalog = query.pack.catalog();
    let current = query
        .current_characteristics_shared(request.object)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(current
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .flat_map(|ability| ability.programs.continuous.iter().copied())
        .filter_map(|id| catalog.program(id))
        .find_map(|program| {
            let Ok(StaticRestriction::OpponentDiscardToBattlefield { amount, counter }) =
                decode_static_restriction(program)
            else {
                return None;
            };
            Some((amount, counter))
        }))
}
