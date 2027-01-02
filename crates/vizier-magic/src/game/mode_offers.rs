//! The modes of an announcement that its player can really choose. A mode
//! that would be illegal cannot be chosen (rule 700.2a), and no form of a
//! spell can be announced that its player cannot complete (rule 601.2).
//!
//! The suspended announcement keeps its whole contract, which a checkpoint is
//! checked against. Only what the player is shown leaves out a mode.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::in_flight::{InFlightAction, InFlightSubject};
use super::{MagicEngine, MagicOutcome, VisibleModeDecision, mode_chooser};
use crate::state::ModeId;
use crate::{SemanticPendingModes, SemanticPendingSubject};

/// Leaves out of `decision` the modes that no answer to it can name.
pub(super) fn narrow(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    decision: &mut VisibleModeDecision,
) {
    let bounds = (decision.minimum, decision.maximum);
    let shown = choosable(engine, cursor, bounds, &decision.modes);
    if shown == decision.modes {
        return;
    }
    decision
        .labels
        .retain(|label, _| shown.contains(&ModeId(*label)));
    decision.budget = engine.mode_subject_budget(cursor.subject, &shown);
    decision.modes = shown;
    decision.maximum = shown_maximum(decision, decision.maximum);
}

/// Whether `decision` shows the modes of its recorded continuation. Only an
/// announcement may leave some out, and it keeps the others in their order.
pub(super) fn shows(decision: &VisibleModeDecision, pending: &SemanticPendingModes) -> bool {
    if decision.minimum != pending.minimum {
        return false;
    }
    if decision.modes == pending.modes {
        return decision.maximum == pending.maximum;
    }
    let announced = match pending.subject {
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::ActivatedAbility { .. } => pending.mana_ability.is_none(),
        SemanticPendingSubject::ResolutionSpell(_)
        | SemanticPendingSubject::ResolutionAbility(_)
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::CombatDeclaration
        | SemanticPendingSubject::TurnBoundary => false,
    };
    let mut recorded = pending.modes.iter();
    announced
        && !decision.modes.is_empty()
        && decision
            .modes
            .iter()
            .all(|mode| recorded.any(|recorded| recorded == mode))
        && decision.maximum == shown_maximum(decision, pending.maximum)
}

/// The most modes that an answer can name when `decision` leaves some out of
/// a choice of up to `maximum`.
fn shown_maximum(decision: &VisibleModeDecision, maximum: u32) -> u32 {
    // The maximum of a weighted choice is its budget.
    if decision.allow_repetition || decision.budget.is_some() {
        return maximum;
    }
    maximum.min(u32::try_from(decision.modes.len()).unwrap_or(u32::MAX))
}

/// The modes of `offered` that an answer to the decision of `cursor` can
/// name. When too few are left for an answer, all of them stay, so a decision
/// never loses its last choice here.
fn choosable(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    (minimum, maximum): (u32, u32),
    offered: &[ModeId],
) -> Vec<ModeId> {
    if offered.len() < 2 || cursor.mana_ability.is_some() || !announces(cursor.subject) {
        return offered.to_vec();
    }
    // One answer names one mode, so the announcement itself tells of each.
    // Otherwise a mode is tested for its own targets: what several cost
    // together depends on the others.
    let single = (minimum, maximum) == (1, 1) && !mode_chooser::handed(cursor);
    let legal: Vec<_> = if single {
        offered
            .iter()
            .copied()
            .filter(|mode| accepts(engine, cursor, *mode))
            .collect()
    } else {
        let completing = engine.completing_modes(cursor.subject, &cursor.cast_choices);
        offered
            .iter()
            .copied()
            .filter(|mode| completing.contains(mode))
            .collect()
    };
    let needed = if engine.mode_subject_allows_repetition(cursor.subject) {
        1
    } else {
        usize::try_from(minimum).unwrap_or(usize::MAX).max(1)
    };
    if legal.len() < needed {
        return offered.to_vec();
    }
    legal
}

/// Whether the announcement goes on after `mode`. A mode that faults is shown:
/// it is a defect to be seen, not an illegal choice.
fn accepts(engine: &MagicEngine, cursor: &InFlightAction, mode: ModeId) -> bool {
    let mut preview = engine.clone();
    let outcome = preview.apply_mode_choice(
        cursor.meta,
        cursor.decision,
        cursor.decision_revision,
        Some(&[mode]),
    );
    !matches!(outcome, MagicOutcome::Rejected(_))
}

/// Whether a player announces modes for this subject as they cast or activate
/// it. The choices of a resolution have rules of their own.
const fn announces(subject: InFlightSubject) -> bool {
    match subject {
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::ActivatedAbility(_) => true,
        InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => false,
    }
}

#[cfg(test)]
#[path = "mode_offers_tests.rs"]
mod tests;
