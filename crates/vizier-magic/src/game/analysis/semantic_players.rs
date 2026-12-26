//! Every participant's player state, sharing the graph's history, event and
//! reference namespaces. Life, counters, mana pools and turn usage are public.
//! The outside-game pool is exported as a count; its cards are not.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::Closure;

#[path = "semantic_player_designations.rs"]
mod player_designations;
use crate::game::analysis::semantic_costs::PaymentEvents;
use crate::game::analysis::semantic_history::History;
use crate::state::{
    CounterBag, EndReason, GameInt, ManaCastRestriction, ManaExpiry, ManaKind, ManaRestrictionId,
    ManaRiderId, OpeningHandState, PlayerParticipation,
};
use crate::{
    SemanticDesignation, SemanticEvent, SemanticObjectReference, SemanticTurn, SimulationError,
};
use vizier_core::PlayerId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticParticipation {
    Playing,
    Lost {
        event: SemanticEvent,
        reason: EndReason,
    },
    Conceded {
        event: SemanticEvent,
    },
    Left {
        event: SemanticEvent,
    },
}

/// One unit of pooled mana, with its source and production event mapped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticManaUnit {
    pub kind: ManaKind,
    pub amount: GameInt,
    pub source: SemanticObjectReference,
    pub produced_by: SemanticEvent,
    pub restrictions: Vec<ManaRestrictionId>,
    pub cast_only: Option<ManaCastRestriction<SemanticObjectReference>>,
    pub riders: Vec<ManaRiderId>,
    pub snow: bool,
    pub expires: ManaExpiry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticTurnUsage {
    pub turn: SemanticTurn,
    pub lands_played: GameInt,
    pub cards_drawn: GameInt,
    pub drew_in_draw_step: bool,
    pub would_draw: bool,
    pub spells_cast: GameInt,
    pub previous_turn_spells_cast: GameInt,
    pub nonhand_spells_cast: GameInt,
    pub qualified_spells_cast: [GameInt; vizier_content_magic::SpellCastQualifier::ALL.len()],
    pub attacks_declared: GameInt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPlayerState {
    pub id: PlayerId,
    pub dungeon: super::dungeon::SemanticDungeonProgress,
    pub participation: SemanticParticipation,
    pub starting_life: GameInt,
    pub life: GameInt,
    pub speed: u8,
    pub speed_triggered_turn: Option<SemanticTurn>,
    pub counters: CounterBag,
    pub designations: Vec<SemanticDesignation>,
    pub unlimited_mana: bool,
    pub mana: Vec<SemanticManaUnit>,
    /// Cards outside the game; their identities are not exported.
    pub outside_game: u32,
    pub turn_usage: SemanticTurnUsage,
    pub failed_draw_attempts: u32,
    pub opening_hand: OpeningHandState,
}

pub(super) fn export(
    closure: &mut Closure<'_>,
    history: &mut History,
    events: &mut PaymentEvents,
) -> Result<Vec<SemanticPlayerState>, SimulationError> {
    let engine = closure.engine;
    let domain = engine.cost_query_regions.as_deref();
    if domain.is_some_and(|domain| {
        !domain.matches(engine.match_id(), engine.state.active_flow_address())
    }) {
        return Err(SimulationError::IncompleteKnowledge);
    }
    let players = &engine.active_game().players;
    if players.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(SimulationError::WorkBudget);
    }
    players
        .values()
        .map(|player| {
            if player.mana.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
                || player.counters.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
            {
                return Err(SimulationError::WorkBudget);
            }
            let participation = match &player.participation {
                PlayerParticipation::Playing => SemanticParticipation::Playing,
                PlayerParticipation::Lost { event, reason } => SemanticParticipation::Lost {
                    event: events.bind(*event)?,
                    reason: *reason,
                },
                PlayerParticipation::Conceded { event } => SemanticParticipation::Conceded {
                    event: events.bind(*event)?,
                },
                PlayerParticipation::Left { event } => SemanticParticipation::Left {
                    event: events.bind(*event)?,
                },
            };
            let mana = player
                .mana
                .iter()
                .map(|unit| {
                    Ok(SemanticManaUnit {
                        kind: unit.kind,
                        amount: unit.amount,
                        source: closure.reference(&unit.source)?,
                        produced_by: events.bind(unit.produced_by)?,
                        restrictions: unit.restrictions.clone(),
                        cast_only: unit
                            .cast_only
                            .as_ref()
                            .map(|restriction| {
                                restriction.try_map(|spell| closure.reference(spell))
                            })
                            .transpose()?,
                        riders: unit.riders.clone(),
                        snow: unit.snow,
                        expires: unit.expires,
                    })
                })
                .collect::<Result<_, SimulationError>>()?;
            let usage = &player.turn_usage;
            Ok(SemanticPlayerState {
                id: player.id,
                dungeon: super::dungeon::export(closure, player.id)?,
                participation,
                starting_life: player.starting_life,
                life: player.life,
                speed: player.speed.value,
                speed_triggered_turn: player
                    .speed
                    .triggered_turn
                    .map(|turn| history.turn(turn))
                    .transpose()?,
                counters: player.counters.clone(),
                designations: player_designations::export(closure, player, history)?,
                unlimited_mana: player.unlimited_mana,
                mana,
                outside_game: u32::try_from(
                    player
                        .outside_game
                        .iter()
                        .filter(|component| {
                            !domain.is_some_and(|domain| domain.excludes_outside(**component))
                        })
                        .count(),
                )
                .map_err(|_| SimulationError::WorkBudget)?
                .checked_add(domain.map_or(0, |domain| domain.outside_unobserved(player.id)))
                .ok_or(SimulationError::WorkBudget)?,
                turn_usage: SemanticTurnUsage {
                    turn: history.turn(usage.turn)?,
                    lands_played: usage.lands_played,
                    cards_drawn: usage.cards_drawn,
                    drew_in_draw_step: usage.drew_in_draw_step,
                    would_draw: usage.would_draw,
                    spells_cast: usage.spells_cast,
                    previous_turn_spells_cast: usage.previous_turn_spells_cast,
                    nonhand_spells_cast: usage.nonhand_spells_cast,
                    qualified_spells_cast: usage.qualified_spells_cast,
                    attacks_declared: usage.attacks_declared,
                },
                failed_draw_attempts: player.failed_draw_attempts,
                opening_hand: player.opening_hand,
            })
        })
        .collect()
}
