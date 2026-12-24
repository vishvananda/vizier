//! A player was attacked when attackers were declared at that player (508.1).
//! Retain that fact independently of creatures subsequently leaving combat.
use std::collections::BTreeSet;

use super::MagicEngine;
use super::query::RulesQuery;
use crate::state::{
    CombatState, DefenderRef, DesignationKindId, DesignationOccurrenceId, DesignationState,
    Duration, MagicEventKind, PhaseKind, RuleTag, RulesSource, StepKind, TurnIdRef, TypedValue,
};
use vizier_core::PlayerId;

pub(crate) const ATTACKED_DESIGNATION: DesignationKindId = DesignationKindId(24);
pub(crate) const RULE: RuleTag = RuleTag(508_001);

#[cfg(test)]
pub(super) fn allows(engine: &MagicEngine, player: PlayerId) -> bool {
    attacked_this_step(&engine.rules_query(), player)
}

/// Whether this is the declare attackers step and `player` was attacked.
pub(super) fn attacked_this_step(query: &RulesQuery<'_>, player: PlayerId) -> bool {
    let flow = query.active_flow();
    let scope = TurnIdRef {
        game: query.active_game().id,
        flow: query.active_flow_id(),
        turn: flow.turn.turn,
    };
    flow.turn.phase == PhaseKind::Combat
        && flow.turn.step == Some(StepKind::DeclareAttackers)
        && query.player(player).is_some_and(|state| {
            state.designations.iter().any(|record| {
                record.kind == ATTACKED_DESIGNATION
                    && record.value == TypedValue::Bool(true)
                    && record.source == RulesSource::Rule(RULE)
                    && record.duration == Duration::UntilEndOfCombat(scope)
            })
        })
}

pub(super) fn record(engine: &MagicEngine, combat: &CombatState) -> Vec<MagicEventKind> {
    let attacked = combat
        .attackers
        .iter()
        .filter_map(|attacker| match attacker.declared_defender {
            DefenderRef::Player(player) => Some(player),
            DefenderRef::Planeswalker(_) | DefenderRef::Battle(_) => None,
        })
        .collect::<BTreeSet<_>>();
    attacked
        .into_iter()
        .filter_map(|player| {
            let before = engine.player(player)?.designations.clone();
            let mut after = before.clone();
            let mut id = DesignationOccurrenceId(engine.state.next_transaction.0);
            while after.iter().any(|record| record.id == id) {
                id.0 = id.0.wrapping_add(1);
            }
            after.push(DesignationState {
                id,
                kind: ATTACKED_DESIGNATION,
                slot: 0,
                value: TypedValue::Bool(true),
                source: RulesSource::Rule(RULE),
                created_at: engine.state.next_timestamp,
                duration: Duration::UntilEndOfCombat(TurnIdRef {
                    game: engine.state.active_game_id(),
                    flow: engine.active_flow_id(),
                    turn: engine.active_flow().turn.turn,
                }),
            });
            Some(MagicEventKind::PlayerDesignationsChanged {
                game: engine.state.active_game_id(),
                player,
                before,
                after,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "combat_casting_restriction_tests.rs"]
pub(super) mod tests;
