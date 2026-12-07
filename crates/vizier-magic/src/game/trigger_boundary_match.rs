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
    let (phase, step) = crate::game::activation_timing::content_step(step);
    part == step.map_or(ScheduledPart::Phase(phase), ScheduledPart::Step)
}
