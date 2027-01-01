//! Stage recipient-bound public player state on a fresh root.

#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    GameInt, MagicEngine, MagicEventKind, ManaUnit, PlayerParticipation, PlayerTurnUsage,
    RootBinder, SemanticEffectBinder, SemanticParticipation, SemanticReferenceGraph,
    SemanticRootHypothesis, SimulationError,
};

/// Every participant needs exactly one hidden-zone allocation. Unlimited
/// resource setup is not a portable production root.
pub(super) fn validate_roster(
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
) -> Result<Vec<vizier_core::PlayerId>, SimulationError> {
    if graph
        .players
        .iter()
        .flat_map(|player| &player.designations)
        .filter(|record| record.kind == crate::state::MONARCH_DESIGNATION)
        .count()
        > 1
    {
        return Err(SimulationError::InvalidObservation);
    }
    let players = graph
        .players
        .iter()
        .map(|player| player.id)
        .collect::<Vec<_>>();
    if hypothesis
        .libraries
        .keys()
        .copied()
        .ne(players.iter().copied())
        || hypothesis.hands.keys().copied().ne(players.iter().copied())
        || (!hypothesis.concealed_group_answers.is_empty()
            && graph.pending_object_group.is_none()
            && graph.pending_discard_placement.is_none())
        || graph.players.iter().any(|player| player.unlimited_mana)
    {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(players)
}

pub(super) fn player_events(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    binder: &mut RootBinder<'_>,
) -> Result<Vec<MagicEventKind>, SimulationError> {
    let game = engine.state.active_game_id();
    let mut events = Vec::new();
    for row in &graph.players {
        let current = engine
            .player(row.id)
            .ok_or(SimulationError::InvalidObservation)?;
        let player = row.id;
        if current.life != row.life {
            events.push(MagicEventKind::LifeChanged {
                game,
                player,
                before: current.life,
                after: row.life,
            });
        }
        let speed = crate::state::PlayerSpeed {
            value: row.speed,
            triggered_turn: row
                .speed_triggered_turn
                .map(|turn| SemanticEffectBinder::turn(binder, turn))
                .transpose()?,
        };
        if !speed.is_valid() {
            return Err(SimulationError::InvalidObservation);
        }
        if current.speed != speed {
            events.push(MagicEventKind::SpeedChanged {
                game,
                player,
                before: current.speed,
                after: speed,
            });
        }
        for (kind, amount) in &row.counters {
            events.push(MagicEventKind::PlayerCounterChanged {
                game,
                player,
                kind: *kind,
                before: current
                    .counters
                    .get(kind)
                    .copied()
                    .unwrap_or(GameInt::new(0)),
                after: *amount,
            });
        }
        let mana = row
            .mana
            .iter()
            .map(|unit| {
                Ok(ManaUnit {
                    kind: unit.kind,
                    amount: unit.amount,
                    source: binder.object(&unit.source)?,
                    produced_by: binder.event(unit.produced_by)?,
                    restrictions: unit.restrictions.clone(),
                    cast_only: unit
                        .cast_only
                        .as_ref()
                        .map(|restriction| restriction.try_map(|spell| binder.object(spell)))
                        .transpose()?,
                    riders: unit.riders.clone(),
                    snow: unit.snow,
                    expires: unit.expires,
                })
            })
            .collect::<Result<Vec<_>, SimulationError>>()?;
        if current.mana != mana {
            events.push(MagicEventKind::ManaChanged {
                game,
                player,
                before: current.mana.clone(),
                after: mana,
            });
        }
        let usage = PlayerTurnUsage {
            turn: SemanticEffectBinder::turn(binder, row.turn_usage.turn)?,
            lands_played: row.turn_usage.lands_played,
            cards_drawn: row.turn_usage.cards_drawn,
            drew_in_draw_step: row.turn_usage.drew_in_draw_step,
            would_draw: row.turn_usage.would_draw,
            spells_cast: row.turn_usage.spells_cast,
            previous_turn_spells_cast: row.turn_usage.previous_turn_spells_cast,
            nonhand_spells_cast: row.turn_usage.nonhand_spells_cast,
            qualified_spells_cast: row.turn_usage.qualified_spells_cast,
            attacks_declared: row.turn_usage.attacks_declared,
        };
        if current.turn_usage != usage {
            events.push(MagicEventKind::TurnUsageChanged {
                game,
                player,
                before: current.turn_usage.clone(),
                after: usage,
            });
        }
        if current.failed_draw_attempts != row.failed_draw_attempts {
            events.push(MagicEventKind::FailedDrawAttemptsChanged {
                game,
                player,
                before: current.failed_draw_attempts,
                after: row.failed_draw_attempts,
            });
        }
        if current.opening_hand != row.opening_hand {
            events.push(MagicEventKind::OpeningHandChanged {
                game,
                player,
                before: current.opening_hand,
                after: row.opening_hand,
            });
        }
        let participation = participation(row.participation, binder)?;
        if current.participation != participation {
            events.push(MagicEventKind::ParticipationChanged {
                game,
                player,
                before: current.participation.clone(),
                after: participation,
            });
        }
        if row
            .designations
            .iter()
            .any(|record| record.kind == crate::state::HARNESSED_DESIGNATION)
        {
            return Err(SimulationError::InvalidObservation);
        }
        if row
            .designations
            .iter()
            .any(|record| record.kind == crate::state::LAST_CHOSEN_PLAYER)
        {
            return Err(SimulationError::InvalidObservation);
        }
        let designations = super::root_designations(engine, &row.designations, binder, None)?;
        if current.designations != designations {
            events.push(MagicEventKind::PlayerDesignationsChanged {
                game,
                player,
                before: current.designations.clone(),
                after: designations,
            });
        }
    }
    Ok(events)
}

/// Stage participation with the turn that requires it, before validating setup.
pub(super) fn participation_events(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    binder: &mut RootBinder<'_>,
) -> Result<Vec<MagicEventKind>, SimulationError> {
    let mut events = Vec::new();
    for row in &graph.players {
        let current = engine
            .player(row.id)
            .ok_or(SimulationError::InvalidObservation)?;
        let after = participation(row.participation, binder)?;
        if current.participation != after {
            events.push(MagicEventKind::ParticipationChanged {
                game: engine.state.active_game_id(),
                player: row.id,
                before: current.participation.clone(),
                after,
            });
        }
    }
    Ok(events)
}

fn participation(
    value: SemanticParticipation,
    binder: &mut RootBinder<'_>,
) -> Result<PlayerParticipation, SimulationError> {
    Ok(match value {
        SemanticParticipation::Playing => PlayerParticipation::Playing,
        SemanticParticipation::Lost { event, reason } => PlayerParticipation::Lost {
            event: binder.event(event)?,
            reason,
        },
        SemanticParticipation::Conceded { event } => PlayerParticipation::Conceded {
            event: binder.event(event)?,
        },
        SemanticParticipation::Left { event } => PlayerParticipation::Left {
            event: binder.event(event)?,
        },
    })
}

/// Grant sources can refer to public cards, stack objects and retained captures.
/// Install the complete queue only after all of those identities are bound.
pub(super) fn install_turn_schedule(
    setup: &mut super::SemanticSetup,
    graph: &SemanticReferenceGraph,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    let after = graph
        .turn
        .try_map_references(binder)
        .map_err(|error| match error {
            crate::state::TurnMapError::Binding(error) => error,
            crate::state::TurnMapError::CollapsedSkippedParts => {
                SimulationError::InvalidObservation
            }
        })?;
    let engine = setup.engine();
    let before = engine.active_flow().turn.clone();
    if before != after {
        setup
            .stage(vec![MagicEventKind::TurnChanged {
                game: engine.state.active_game_id(),
                flow: engine.active_flow_id(),
                before,
                after,
            }])
            .map_err(super::setup_error)?;
    }
    Ok(())
}

/// Restore the game fact before placing permanents and evaluating their rules.
pub(super) fn install_day_night(
    setup: &mut super::SemanticSetup,
    graph: &SemanticReferenceGraph,
) -> Result<(), SimulationError> {
    let engine = setup.engine();
    let before = engine.state.active_instance().day_night;
    if before != graph.day_night {
        setup
            .stage(vec![MagicEventKind::DayNightChanged {
                game: engine.state.active_game_id(),
                before,
                after: graph.day_night,
            }])
            .map_err(super::setup_error)?;
    }
    Ok(())
}
