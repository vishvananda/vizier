//! Cards in graveyards whose abilities observe the acts of players, draws,
//! changes of life totals, day and night, activations and declarations of
//! attackers (rules 113.6k and 603.2).
//!
//! The pack indexes the printed faces that have such an ability, so a pack
//! without one reads no graveyard. Otherwise the work of one watched event is
//! linear in the graveyard cards.

use vizier_content_magic::{AbilityDefinition, TriggerEventKind};
use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::query::RulesQuery;
use crate::CardPack;
use crate::state::{MagicState, ObjectReference, ZoneKind};

/// One ability of one card in a graveyard, which its owner controls (rule
/// 113.8).
pub(super) struct GraveyardWatcher<'a> {
    pub(super) object: ObjectId,
    pub(super) source: ObjectReference,
    pub(super) controller: PlayerId,
    pub(super) ability: &'a AbilityDefinition,
}

/// Whether no card of the active game can observe an event from a graveyard:
/// the pack has no such face, or every graveyard is empty.
pub(super) fn none_waits(state: &MagicState, pack: &CardPack) -> bool {
    // A subgame that has ended leaves the state before its main game is
    // selected again (rule 729.5).
    let Some(game) = state.instances.get(state.active_game_id()) else {
        return true;
    };
    pack.graveyard_watch_triggers.is_empty()
        || game.players.values().all(|player| {
            game.regions
                .get(player.regions.graveyard)
                .is_none_or(|region| region.loose_objects.is_empty())
        })
}

pub(super) fn watching(
    query: RulesQuery<'_>,
    event: TriggerEventKind,
) -> Result<Vec<GraveyardWatcher<'_>>, EngineFault> {
    let index = &query.pack.graveyard_watch_triggers;
    let mut watchers = Vec::new();
    if index.is_empty() {
        return Ok(watchers);
    }
    for player in query.players_in_apnap_order_iter() {
        let Some(graveyard) = query.optional_location(ZoneKind::Graveyard, Some(player)) else {
            continue;
        };
        for object in query.objects_in(graveyard) {
            let Some(abilities) = query
                .object(*object)
                .and_then(|state| state.representation.card_like())
                .and_then(|card| index.get(&card.face.face))
            else {
                continue;
            };
            for id in abilities {
                let ability = query
                    .pack
                    .catalog()
                    .ability(*id)
                    .ok_or(EngineFault::AbilityDefinition)?;
                if ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(event))
                {
                    watchers.push(GraveyardWatcher {
                        object: *object,
                        source: ObjectReference::Live(*object),
                        controller: query.owner(*object).ok_or(EngineFault::TriggerPlayer)?,
                        ability,
                    });
                }
            }
        }
    }
    Ok(watchers)
}
