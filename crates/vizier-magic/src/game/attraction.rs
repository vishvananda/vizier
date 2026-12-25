//! Attractions (rules 701.51, 701.52, 703.4g and 717).
//!
//! An Attraction deck is the deck of a player in the command zone. Each card
//! in it has the lit numbers of the printing that the player plays with, held
//! as a designation of the physical card. Work is one pass over the
//! battlefield for each roll.

use vizier_content_magic::{AbilityZone, TriggerEventKind};
use vizier_core::{EventSeq, ObjectId, PlayerId};

use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::triggers::ObservedTrigger;
use super::{EngineFault, MagicEngine, random_outcome};
use crate::state::{
    ATTRACTION_LIGHTS, MagicEventKind, MagicState, ObjectState, PerformedKeywordAction,
    RegionPlacement, TypedValue, ZoneChangeRequest, ZoneKind,
};

/// Rule 701.51b: the top `count` cards of the Attraction deck of `player`
/// enter the battlefield under that player's control. A player without such a
/// deck opens nothing.
pub(super) fn open(
    query: RulesQuery<'_>,
    player: PlayerId,
    count: u32,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let Some(deck) = query.optional_location(ZoneKind::Command, Some(player)) else {
        return Ok(Vec::new());
    };
    let count = usize::try_from(count).map_err(|_| EngineFault::ProgramEvaluation)?;
    let battlefield = query.location(ZoneKind::Battlefield, None);
    let timestamp = query.magic_state().next_timestamp;
    Ok(query
        .objects_in(deck)
        .iter()
        .rev()
        .take(count)
        .copied()
        .filter(|card| {
            query.object(*card).is_some_and(|card| {
                crate::state::attraction::is_attraction_object(query.pack.catalog(), card)
            })
        })
        .map(|card| {
            ZoneChangeRequest::move_to(
                card,
                query.address().game,
                battlefield,
                RegionPlacement::Top,
                super::actions::permanent(player, timestamp, false),
            )
        })
        .collect())
}

fn lights(query: RulesQuery<'_>, object: &ObjectState) -> u8 {
    object
        .representation
        .card_like()
        .into_iter()
        .flat_map(|card| card.components().iter())
        .filter_map(|id| query.magic_state().components.get(*id))
        .flat_map(|component| &component.designations)
        .find(|designation| designation.kind == ATTRACTION_LIGHTS)
        .and_then(|designation| {
            if let TypedValue::Integer(bits) = &designation.value {
                u8::try_from(bits.get()).ok()
            } else {
                None
            }
        })
        .unwrap_or(0)
}

/// Rules 701.52a and 717.4: the Attractions that `player` controls and that
/// the roll of this turn visits.
fn attractions(query: RulesQuery<'_>, player: PlayerId) -> Vec<ObjectId> {
    query
        .objects_in(query.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|id| {
            query.object(*id).is_some_and(|object| {
                crate::state::attraction::is_attraction_object(query.pack.catalog(), object)
                    && query.controller(*id) == Some(player)
                    && !matches!(&object.role,
                        crate::state::ObjectRole::Permanent(permanent) if permanent.phased_out)
            })
        })
        .collect()
}

/// Rule 702.159a: the visit abilities of one visited Attraction.
pub(super) fn collect(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    object: ObjectId,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let query = queries
        .for_flow(state, state.active_flow_address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    super::specialize::collect_own(
        &query,
        (object, AbilityZone::Battlefield),
        TriggerEventKind::AttractionVisited,
        caused_by,
        output,
    )
}

impl MagicEngine {
    /// The turn-based roll to visit of the precombat main phase of `player`.
    pub(super) fn roll_to_visit_events(
        &self,
        player: PlayerId,
    ) -> Result<Vec<MagicEventKind>, EngineFault> {
        let query = self.rules_query();
        let visited = attractions(query, player);
        if visited.is_empty() {
            return Ok(Vec::new());
        }
        let game = self.state.active_game_id();
        let mut events = Vec::new();
        let mut rng = self.state.rng;
        let mut highest = 0;
        for _ in 0..=super::resolution_evaluation::extra_dice(self, player)? {
            let (index, after, outcome) = random_outcome::index(game, rng, 6)?;
            rng = after;
            highest = highest.max(index);
            events.push(outcome);
        }
        let result = highest + 1;
        let result = u64::try_from(result).map_err(|_| EngineFault::ProgramEvaluation)?;
        let performed = |action, object| MagicEventKind::KeywordActionPerformed {
            game,
            player,
            action,
            amount: result,
            object,
            other: None,
        };
        events.push(performed(PerformedKeywordAction::RollDie, None));
        events.extend(
            visited
                .into_iter()
                .filter(|id| {
                    query.object(*id).is_some_and(|object| {
                        result < 7 && lights(query, object) >> result & 1 == 1
                    })
                })
                .map(|id| performed(PerformedKeywordAction::VisitAttraction, Some(id))),
        );
        Ok(events)
    }
}
