//! Phase triggers and step triggers share the turn boundary vocabulary.
use crate::game::boundary::{BoundaryEdge, BoundaryOccurrence, BoundaryTransition};
use crate::state::{PhaseKind, ScheduledPart};
use vizier_content_magic::TriggerStep;

pub(super) fn started(transition: &BoundaryTransition) -> Option<BoundaryOccurrence> {
    transition.started_step().or_else(|| {
        transition.occurrences.iter().copied().find(|boundary| {
            boundary.edge == BoundaryEdge::Start
                && matches!(
                    boundary.part,
                    ScheduledPart::Phase(PhaseKind::PrecombatMain | PhaseKind::PostcombatMain)
                )
        })
    })
}

pub(super) fn matches(step: TriggerStep, part: ScheduledPart) -> bool {
    crate::game::activation_timing::step_begins(step, part)
}

#[test]
fn postcombat_phase_kind_matches_each_occurrence() {
    let step = TriggerStep::PostcombatMainPhase;
    let phases = [
        PhaseKind::PrecombatMain,
        PhaseKind::Combat,
        PhaseKind::PostcombatMain,
        PhaseKind::Combat,
        PhaseKind::PostcombatMain,
        PhaseKind::Ending,
    ];
    assert_eq!(
        phases.map(|phase| matches(step, ScheduledPart::Phase(phase))),
        [false, false, true, false, true, false]
    );
    assert!(!matches(
        step,
        ScheduledPart::Step(crate::state::StepKind::EndOfCombat)
    ));
}
