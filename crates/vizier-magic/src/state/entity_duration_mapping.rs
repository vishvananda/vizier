#![forbid(clippy::wildcard_enum_match_arm)]
//! Duration construction shares the production vocabulary. A scope callback maps
//! the complete game/flow/turn tuple; flow IDs alone are not globally unique.
use super::{Duration, TurnIdRef};

#[cfg(test)]
#[path = "entity_duration_mapping_tests.rs"]
mod tests;

impl<O, T, E, U, G, F> Duration<O, T, E, U, G, F> {
    /// Rebind duration identities without restarting or evaluating the duration.
    /// Callers must preserve tap-epoch equality, scoped turn relationships and
    /// remaining event distance for event-count deadlines, not merely order.
    ///
    /// # Errors
    /// Propagates a missing binding without changing the original duration.
    pub fn try_map_references<O2, T2, E2, U2, G2, F2, X>(
        &self,
        mut object: impl FnMut(&O) -> Result<O2, X>,
        mut timestamp: impl FnMut(&T) -> Result<T2, X>,
        mut event: impl FnMut(&E) -> Result<E2, X>,
        mut scope: impl FnMut(&G, &F, &U) -> Result<TurnIdRef<G2, F2, U2>, X>,
    ) -> Result<Duration<O2, T2, E2, U2, G2, F2>, X> {
        Ok(match self {
            Self::Permanent => Duration::Permanent,
            Self::UntilEndOfTurn(turn) => {
                Duration::UntilEndOfTurn(scope(&turn.game, &turn.flow, &turn.turn)?)
            }
            Self::UntilEndOfCombat(turn) => {
                Duration::UntilEndOfCombat(scope(&turn.game, &turn.flow, &turn.turn)?)
            }
            Self::UntilNextTurn {
                game,
                flow,
                player,
                created_during,
            } => {
                let turn = scope(game, flow, created_during)?;
                Duration::UntilNextTurn {
                    game: turn.game,
                    flow: turn.flow,
                    player: *player,
                    created_during: turn.turn,
                }
            }
            Self::UntilNextStep {
                game,
                flow,
                player,
                step,
                created_during,
            } => {
                let turn = scope(game, flow, created_during)?;
                Duration::UntilNextStep {
                    game: turn.game,
                    flow: turn.flow,
                    player: *player,
                    step: *step,
                    created_during: turn.turn,
                }
            }
            Self::MiracleReveal { source, ability } => Duration::MiracleReveal {
                source: object(source)?,
                ability: *ability,
            },
            Self::ForecastReveal {
                source,
                scope: turn,
            } => Duration::ForecastReveal {
                source: object(source)?,
                scope: scope(&turn.game, &turn.flow, &turn.turn)?,
            },
            Self::UntilControllerUntap(target) => Duration::UntilControllerUntap(object(target)?),
            Self::WhileSource(source) => Duration::WhileSource(object(source)?),
            Self::WhileSourceControlled(source) => Duration::WhileSourceControlled(object(source)?),
            Self::DuringNextTurn {
                game,
                flow,
                player,
                created_during,
            } => {
                let turn = scope(game, flow, created_during)?;
                Duration::DuringNextTurn {
                    game: turn.game,
                    flow: turn.flow,
                    player: *player,
                    created_during: turn.turn,
                }
            }
            Self::WhileSourceRemainsTapped {
                source,
                tap_state_epoch,
            } => Duration::WhileSourceRemainsTapped {
                source: object(source)?,
                tap_state_epoch: timestamp(tap_state_epoch)?,
            },
            Self::UntilEvent(deadline) => Duration::UntilEvent(event(deadline)?),
            Self::Uses(remaining) => Duration::Uses(*remaining),
            Self::UntilOccurrence { scope: turn, event } => Duration::UntilOccurrence {
                scope: scope(&turn.game, &turn.flow, &turn.turn)?,
                event: *event,
            },
        })
    }
}
