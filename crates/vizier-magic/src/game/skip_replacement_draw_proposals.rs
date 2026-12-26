//! The record that a player would draw a card, for a rule that watches only
//! the first such draw of a turn. A replaced draw counts, so the history of
//! drawn cards does not answer this.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_core::PlayerId;

use super::super::MagicEngine;
use super::super::command::BoundaryPlan;
use crate::state::{MagicEventKind, PlayerTurnUsage};

/// Whether such a draw of `player` is recorded this turn. A usage that the
/// plan writes is newer than the state, also when it begins a turn.
pub(super) fn would_draw(
    engine: &MagicEngine,
    before: &[MagicEventKind],
    player: PlayerId,
) -> bool {
    planned_usage(before, player).map_or_else(
        || {
            engine.player(player).is_some_and(|state| {
                state.turn_usage.turn == engine.active_flow().turn.turn
                    && state.turn_usage.would_draw
            })
        },
        |usage| usage.would_draw,
    )
}

/// The turn usage of `player` after the last change that the plan makes to it.
fn planned_usage(events: &[MagicEventKind], player: PlayerId) -> Option<&PlayerTurnUsage> {
    events.iter().rev().find_map(|event| {
        if let MagicEventKind::TurnUsageChanged {
            player: changed,
            after,
            ..
        } = event
        {
            (*changed == player).then_some(after)
        } else {
            None
        }
    })
}

/// Note a draw that another replacement takes before the draw rules are
/// asked. The first draw of a draw step does not count.
pub(in crate::game) fn note_taken(engine: &MagicEngine, plan: &mut BoundaryPlan, player: PlayerId) {
    let turn_draw_step = super::planned_turn_draw_step_player(plan) == Some(player);
    let first_of_step = super::planned_draw_step_player(engine, plan) == Some(player)
        && (turn_draw_step || !super::drew_in_draw_step(engine, player));
    if !first_of_step {
        let mut proposed = Proposed::default();
        proposed.note(player);
        proposed.record(engine, plan);
    }
}

/// The players of a plan who would draw a card beside the first of their draw
/// step.
#[derive(Default)]
pub(super) struct Proposed(BTreeSet<PlayerId>);

impl Proposed {
    pub(super) fn note(&mut self, player: PlayerId) {
        self.0.insert(player);
    }

    pub(super) fn holds(&self, player: PlayerId) -> bool {
        self.0.contains(&player)
    }

    /// Write the fact with the plan, after any change that the plan already
    /// makes to the usage. Only a pack with a rule that excepts the first draw
    /// of a draw step reads it.
    pub(super) fn record(self, engine: &MagicEngine, plan: &mut BoundaryPlan) {
        if !engine.pack.has_first_draw_exceptions() {
            return;
        }
        for player in self.0 {
            if would_draw(engine, &plan.before, player) {
                continue;
            }
            let Some(before) = planned_usage(&plan.before, player)
                .or_else(|| engine.player(player).map(|state| &state.turn_usage))
                .cloned()
            else {
                continue;
            };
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{GameInstanceId, TurnId};

    fn change(player: PlayerId, lands: i64) -> MagicEventKind {
        let before = PlayerTurnUsage {
            turn: TurnId(1),
            lands_played: lands.into(),
            cards_drawn: 0.into(),
            drew_in_draw_step: false,
            would_draw: false,
            spells_cast: 0.into(),
            previous_turn_spells_cast: 0.into(),
            nonhand_spells_cast: 0.into(),
            qualified_spells_cast: [0.into(); vizier_content_magic::SpellCastQualifier::ALL.len()],
            attacks_declared: 0.into(),
        };
        MagicEventKind::TurnUsageChanged {
            game: GameInstanceId::from_index(0),
            player,
            after: before.clone(),
            before,
        }
    }

    /// The record follows the last change that the plan makes to the usage of
    /// that player, as an extra draw step does.
    #[test]
    fn a_plan_that_changes_the_usage_is_read_last() {
        let events = [
            change(PlayerId(0), 1),
            change(PlayerId(0), 2),
            change(PlayerId(1), 3),
        ];
        let lands = |player| planned_usage(&events, player).map(|usage| usage.lands_played.get());
        assert_eq!(lands(PlayerId(0)), Some(2));
        assert_eq!(lands(PlayerId(1)), Some(3));
        assert_eq!(lands(PlayerId(2)), None);
    }
}
