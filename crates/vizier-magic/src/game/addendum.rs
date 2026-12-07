//! Capture casting timing, rather than observing resolution timing (CR 207.2c).
use super::MagicEngine;
use crate::state::PhaseKind;
use vizier_content_magic::ProgramId;
use vizier_core::PlayerId;
use vizier_rules::{Operation, QueryKind};

pub(super) fn capture(
    engine: &MagicEngine,
    caster: PlayerId,
    program: ProgramId,
) -> Option<PlayerId> {
    let turn = &engine.rules_query().active_flow().turn;
    (turn.player.active() == Some(caster)
        && matches!(
            turn.phase,
            PhaseKind::PrecombatMain | PhaseKind::PostcombatMain
        )
        && engine
            .pack
            .catalog()
            .program(program)
            .is_some_and(|program| observes(&program.operations)))
    .then_some(caster)
}

fn observes(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::Query {
            kind: QueryKind::SpellCastDuringOwnMainPhase,
            ..
        } => true,
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => observes(then_operations) || observes(else_operations),
        Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } => observes(operations),
        _ => false,
    })
}

#[cfg(test)]
#[path = "addendum_tests.rs"]
pub(crate) mod tests;
