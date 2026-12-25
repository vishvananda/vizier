//! The starting player (rule 103.1).
//!
//! The history keeps one fact of the game when a player other than the
//! lowest-numbered one took the first turn, and none otherwise. A pack whose
//! programs read no player fact keeps none at all. The fact is recorded
//! before the game begins, so it is the first one, and a read takes constant
//! time.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::PlayerId;

use super::query::RulesQuery;
use super::turn_history::GameObservations;
use crate::state::{
    GameInstanceId, GameInt, HistoryFact, HistoryFactKind, HistoryObservation,
    HistoryObservationKind, HistorySpan, MagicEventKind, MagicState, PlayerTally, RulesHistory,
};

/// Who took the first turn of this game.
pub(super) fn of(query: RulesQuery<'_>) -> Option<PlayerId> {
    recorded(&query.active_game().rules_history)
        .or_else(|| query.active_game().players.keys().next().copied())
}

fn recorded<R, T, F>(history: &RulesHistory<R, T, F>) -> Option<PlayerId> {
    if let Some(HistoryFactKind::Tallied {
        player,
        tally: PlayerTally::Started,
        ..
    }) = history.facts.first().map(|fact| &fact.kind)
    {
        Some(*player)
    } else {
        None
    }
}

fn lowest(state: &MagicState, game: GameInstanceId) -> Option<PlayerId> {
    state.instances.get(game)?.players.keys().next().copied()
}

/// A game whose seats are filled with a starting player already named.
pub(super) fn record_setup(state: &mut MagicState, player: PlayerId) {
    let game = state.active_game_id();
    if lowest(state, game) == Some(player) {
        return;
    }
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return;
    };
    let fact = HistoryFact {
        flow: context.address().flow,
        turn: context.flow().turn.turn,
        span: HistorySpan::Game,
        kind: HistoryFactKind::Tallied {
            player,
            tally: PlayerTally::Started,
            amount: GameInt::new(1),
        },
    };
    if let Some(instance) = state.instances.get_mut(game) {
        instance.rules_history.record(fact);
    }
}

/// Drop what the setup of a rebuilt root recorded. Its first seat to act is
/// the active player of the exported turn, and the exported history says who
/// started.
pub(super) fn forget_setup(history: &mut RulesHistory) {
    if recorded(history).is_some() {
        std::sync::Arc::make_mut(&mut history.facts).remove(0);
    }
    // The turn changes of a rebuilt root began no turn of the game.
    let began = |fact: &HistoryFact<_, _, _>| {
        matches!(
            fact.kind,
            HistoryFactKind::Tallied {
                tally: PlayerTally::TurnsBegunInGame,
                ..
            }
        )
    };
    if history.facts.iter().any(began) {
        std::sync::Arc::make_mut(&mut history.facts).retain(|fact| !began(fact));
    }
}

/// The choice of who plays first moves the first turn (rule 103.1).
pub(super) fn observe(state: &MagicState, event: &MagicEventKind, facts: &mut GameObservations) {
    let MagicEventKind::TurnChanged { game, after, .. } = event else {
        return;
    };
    let player = after.normal_turn_player;
    if !super::turn::in_opening_setup(state) || lowest(state, *game) == Some(player) {
        return;
    }
    let Some(context) = state.active_or_enclosing_flow(*game) else {
        return;
    };
    facts.push(
        *game,
        HistoryObservation {
            flow: context.address().flow,
            turn: context.flow().turn.turn,
            kind: HistoryObservationKind::Tallied {
                player,
                tally: PlayerTally::Started,
                amount: GameInt::new(1),
            },
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ObjectReference;

    type History = RulesHistory<ObjectReference, u32, u32>;

    fn tallied(
        player: PlayerId,
        tally: PlayerTally,
        span: HistorySpan,
    ) -> HistoryFact<ObjectReference, u32, u32> {
        HistoryFact {
            flow: 0,
            turn: 1,
            span,
            kind: HistoryFactKind::Tallied {
                player,
                tally,
                amount: GameInt::new(1),
            },
        }
    }

    #[test]
    fn a_thousand_later_facts_do_not_change_who_started() {
        let mut history = History::default();
        history.record(tallied(
            PlayerId(2),
            PlayerTally::Started,
            HistorySpan::Game,
        ));
        for _ in 0..1_000 {
            history.record(tallied(PlayerId(1), PlayerTally::Scried, HistorySpan::Turn));
        }
        assert_eq!(recorded(&history), Some(PlayerId(2)));
        let mut unrecorded = History::default();
        unrecorded.record(tallied(PlayerId(1), PlayerTally::Scried, HistorySpan::Turn));
        assert_eq!(recorded(&unrecorded), None);
    }
}
