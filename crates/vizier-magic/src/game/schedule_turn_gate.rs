//! A delayed trigger for "that turn's end step" of a granted extra turn. It
//! waits under a kind that no boundary matches. As its turn begins it becomes an
//! ordinary next-end-step trigger that lapses with that turn, so a turn that
//! ends without an end step never fires it (rules 500.7, 603.7b and 724.1).
//! A granted turn that is skipped never begins. "The end step of your next
//! turn" waits in the same way for the next turn of its controller that
//! begins after its creation.
//!
//! Work: one visit of each active effect at the start of a turn.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::PlayerId;
use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};

use crate::state::{RuleTag, TypedValue};

use crate::state::{
    Duration, EffectKind, EffectState, MagicEventKind, RulesSource, TurnGrant, TurnId, TurnIdRef,
};

use crate::game::query::RulesQuery;

/// Waits for the extra turn that the creating resolution granted.
pub(in crate::game) const THAT_TURN_WAITS: RuleTag = RuleTag(603_040);
/// Waits for the next turn of the controller.
pub(in crate::game) const NEXT_TURN_WAITS: RuleTag = RuleTag(603_060);
/// Waits for the next turn of a player named at creation.
pub(in crate::game) const PLAYER_TURN_WAITS: RuleTag = RuleTag(603_087);
/// Whether a trigger of this schedule can have this kind: the kind that it was
/// registered with, or the end-step kind that it has after its turn began.
pub(in crate::game) fn has_kind(boundary: ScheduleBoundaryKind, kind: RuleTag) -> bool {
    super::schedule_event_kind(boundary) == kind
        || matches!(
            boundary.step,
            ScheduleStep::ThatTurnEnd
                | ScheduleStep::NextTurnEnd
                | ScheduleStep::CapturedPlayerNextTurnEnd
        ) && kind == super::NEXT_END_STEP_SCHEDULE
}

/// Whether the turn that begins opens this waiting trigger.
fn opens(effect: &EffectState, active: PlayerId, granted: Option<&TurnGrant>) -> bool {
    let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
        return false;
    };
    // Each turn that begins after the creation is a later turn.
    if delayed.event_kind == NEXT_TURN_WAITS {
        return effect.controller == Some(active);
    }
    if delayed.event_kind == PLAYER_TURN_WAITS {
        return matches!(effect.captured.last(), Some(TypedValue::Player(player)) if *player == active);
    }
    let Some(granted) = granted else {
        return false;
    };
    // Extra turns are taken last granted first (rule 500.7), so the first
    // turn of this source that begins after a trigger's creation, and that
    // was granted before it, is the one that its resolution granted.
    delayed.event_kind == THAT_TURN_WAITS
        && effect.created_at >= granted.created_at
        && matches!((&effect.source, &granted.source),
            (RulesSource::Object(creator), Some(source)) if creator == source)
}

/// The changes that open the waiting triggers as the granted `turn` begins.
pub(in crate::game) fn open(
    query: RulesQuery<'_>,
    turn: TurnId,
    active: PlayerId,
    granted: Option<&TurnGrant>,
) -> Vec<MagicEventKind> {
    if query.magic_state().effects().is_empty() {
        return Vec::new();
    }
    let (game, flow) = (query.address().game, query.address().flow);
    query
        .effects()
        .filter(|(_, effect)| effect.flow == Some(flow) && opens(effect, active, granted))
        .map(|(id, effect)| {
            let mut after = effect.clone();
            if let EffectKind::DelayedTrigger(delayed) = &mut after.kind {
                if delayed.event_kind == PLAYER_TURN_WAITS {
                    // Only the turn gate reads the player. Once armed, keep
                    // the exact object set (including an empty one).
                    after.captured.pop();
                }
                delayed.event_kind = super::NEXT_END_STEP_SCHEDULE;
            }
            after.duration = Duration::UntilEndOfTurn(TurnIdRef { game, flow, turn });
            MagicEventKind::EffectChanged {
                effect: id,
                before: Box::new(effect.clone()),
                after: Box::new(after),
            }
        })
        .collect()
}
