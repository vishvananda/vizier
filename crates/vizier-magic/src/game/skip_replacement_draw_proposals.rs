//! The record that a player would draw a card, for a rule that watches only
//! the first such draw of a turn. A replaced draw counts, so the history of
//! drawn cards does not answer this.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_core::PlayerId;

use super::super::MagicEngine;
use super::super::command::BoundaryPlan;
use crate::state::MagicEventKind;

/// Whether the state records such a draw of `player` this turn.
pub(super) fn would_draw(engine: &MagicEngine, player: PlayerId) -> bool {
    engine.player(player).is_some_and(|state| {
        state.turn_usage.turn == engine.active_flow().turn.turn && state.turn_usage.would_draw
    })
}

/// The players of a plan who would draw a card beside the first of their draw
/// step.
#[derive(Default)]
pub(super) struct Proposed(BTreeSet<PlayerId>);

impl Proposed {
    pub(super) fn note(&mut self, player: PlayerId) {
        self.0.insert(player);
    }

    /// Write the fact with the plan. Only a pack with a rule that excepts the
    /// first draw of a draw step reads it.
    pub(super) fn record(self, engine: &MagicEngine, plan: &mut BoundaryPlan) {
        if !engine.pack.has_first_draw_exceptions() {
            return;
        }
        for player in self.0 {
            if would_draw(engine, player) {
                continue;
            }
            let Some(state) = engine.player(player) else {
                continue;
            };
            let before = state.turn_usage.clone();
            let mut after = before.clone();
            after.would_draw = true;
            plan.before.push(MagicEventKind::TurnUsageChanged {
                game: engine.state.active_game_id(),
                player,
                before,
                after,
            });
        }
    }
}
