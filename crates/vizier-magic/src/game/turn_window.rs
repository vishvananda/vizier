//! Where the game is in the turn, as a rule that names a part of a turn reads
//! it ("cast this spell only during ...", rules 500 to 514 and 601.3).

use vizier_core::PlayerId;
use vizier_rules::TurnWindow;

use super::query::RulesQuery;
use crate::state::{PhaseKind, StepKind};

/// Whether `window` is open now. Only `AttackedThisStep` reads `player`. Each
/// window reads the turn and at most one record of one player.
pub(super) fn is_open(query: &RulesQuery<'_>, window: TurnWindow, player: PlayerId) -> bool {
    let turn = &query.active_flow().turn;
    let (phase, step) = (turn.phase, turn.step);
    let in_step = |wanted_phase, wanted_step| phase == wanted_phase && step == Some(wanted_step);
    match window {
        TurnWindow::BeforeAttackersDeclared => before_attackers(query),
        TurnWindow::Combat => phase == PhaseKind::Combat,
        TurnWindow::Upkeep => in_step(PhaseKind::Beginning, StepKind::Upkeep),
        TurnWindow::DrawStep => in_step(PhaseKind::Beginning, StepKind::Draw),
        TurnWindow::EndStep => in_step(PhaseKind::Ending, StepKind::End),
        TurnWindow::DeclareAttackersStep => in_step(PhaseKind::Combat, StepKind::DeclareAttackers),
        TurnWindow::DeclareBlockersStep => in_step(PhaseKind::Combat, StepKind::DeclareBlockers),
        TurnWindow::EndOfCombatStep => in_step(PhaseKind::Combat, StepKind::EndOfCombat),
        TurnWindow::BeforeBlockersDeclared => before_blockers(phase, step),
        TurnWindow::BeforeCombatDamage => {
            before_blockers(phase, step) || in_step(PhaseKind::Combat, StepKind::DeclareBlockers)
        }
        TurnWindow::AfterBlockersDeclared => {
            phase == PhaseKind::Combat
                && match step {
                    Some(
                        StepKind::DeclareBlockers
                        | StepKind::FirstStrikeCombatDamage
                        | StepKind::CombatDamage,
                    ) => true,
                    // With no attackers no blockers are declared (rule 508.8).
                    Some(StepKind::EndOfCombat) => attacks_declared(query),
                    Some(
                        StepKind::Untap
                        | StepKind::Upkeep
                        | StepKind::Draw
                        | StepKind::BeginningOfCombat
                        | StepKind::DeclareAttackers
                        | StepKind::End
                        | StepKind::Cleanup,
                    )
                    | None => false,
                }
        }
        TurnWindow::MainPhase => {
            matches!(phase, PhaseKind::PrecombatMain | PhaseKind::PostcombatMain) && step.is_none()
        }
        TurnWindow::BeforeCombat => {
            matches!(phase, PhaseKind::Beginning | PhaseKind::PrecombatMain)
        }
        TurnWindow::AfterCombat => {
            matches!(phase, PhaseKind::PostcombatMain | PhaseKind::Ending)
        }
        TurnWindow::AfterUpkeep => phase != PhaseKind::Beginning || step == Some(StepKind::Draw),
        TurnWindow::AttackedThisStep => {
            super::combat_casting_restriction::attacked_this_step(query, player)
        }
    }
}

/// No attacker has been declared this turn and combat has not passed its
/// declare attackers step.
pub(super) fn before_attackers(query: &RulesQuery<'_>) -> bool {
    let turn = &query.active_flow().turn;
    query
        .active_player()
        .and_then(|active| query.player(active))
        .is_some_and(|state| state.turn_usage.attacks_declared == 0_i64.into())
        && (matches!(turn.phase, PhaseKind::Beginning | PhaseKind::PrecombatMain)
            || (turn.phase == PhaseKind::Combat && turn.step == Some(StepKind::BeginningOfCombat)))
}

fn attacks_declared(query: &RulesQuery<'_>) -> bool {
    query
        .active_player()
        .and_then(|active| query.player(active))
        .is_some_and(|state| state.turn_usage.attacks_declared > 0_i64.into())
}

fn before_blockers(phase: PhaseKind, step: Option<StepKind>) -> bool {
    matches!(
        (phase, step),
        (PhaseKind::Beginning, _)
            | (PhaseKind::PrecombatMain, None)
            | (
                PhaseKind::Combat,
                Some(StepKind::BeginningOfCombat | StepKind::DeclareAttackers)
            )
    )
}
