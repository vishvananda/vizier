use vizier_core::{ObjectId, PlayerId};

use super::command::faulted;
use super::in_flight::{InFlightAction, OptionalUntapProgress};
use super::turn::{UntapSelectionProgress, UntapStepPlan};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingTapStateDecision};

impl MagicEngine {
    pub(super) fn suspend_optional_untap_choice(
        &mut self,
        meta: MagicCommandMeta,
        player: PlayerId,
        target: ObjectId,
        progress: OptionalUntapProgress,
    ) -> MagicOutcome {
        let in_flight = match self.in_flight.take() {
            Some(mut value) => {
                if let Err(error) =
                    value.continue_optional_untap_choice(player, target, progress.clone())
                {
                    self.in_flight = Some(value);
                    return faulted(error);
                }
                value
            }
            None => match InFlightAction::for_optional_untap_choice(
                &self.state,
                meta,
                player,
                target,
                progress,
            ) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            },
        };
        let pending = PendingTapStateDecision {
            id: in_flight.decision,
            player,
            authority: self
                .decision_authority(player)
                .expect("validated optional untap player"),
            source: target,
            target,
            expected_revision: in_flight.decision_revision,
        };
        self.in_flight = Some(in_flight);
        MagicOutcome::SuspendedTapState(pending)
    }

    pub(super) fn finish_optional_untap_choice(
        &mut self,
        meta: MagicCommandMeta,
        target: ObjectId,
        mut progress: OptionalUntapProgress,
        tapped: bool,
        mut in_flight: InFlightAction,
    ) -> MagicOutcome {
        let plan = match self.optional_untap_plan(target, &progress, &in_flight) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        if tapped {
            progress.kept_tapped.push(target);
            progress.kept_tapped.sort_unstable();
        }
        if let Some(next) = progress.remaining.first().copied() {
            progress.remaining.remove(0);
            if let Err(error) =
                in_flight.continue_optional_untap_choice(plan.next, next, progress.clone())
            {
                return faulted(error);
            }
            let pending = PendingTapStateDecision {
                id: in_flight.decision,
                player: plan.next,
                authority: self
                    .decision_authority(plan.next)
                    .expect("validated optional untap player"),
                source: next,
                target: next,
                expected_revision: in_flight.decision_revision,
            };
            self.in_flight = Some(in_flight);
            MagicOutcome::SuspendedTapState(pending)
        } else {
            self.commit_untap_step(
                meta,
                plan,
                &progress.constrained_choices,
                &progress.kept_tapped,
            )
        }
    }

    pub(super) fn current_optional_untap_choice(
        &self,
        target: ObjectId,
        progress: &OptionalUntapProgress,
    ) -> Option<PlayerId> {
        self.optional_untap_plan(target, progress, self.in_flight.as_ref()?)
            .ok()
            .map(|plan| plan.next)
    }

    fn optional_untap_plan(
        &self,
        target: ObjectId,
        progress: &OptionalUntapProgress,
        in_flight: &InFlightAction,
    ) -> Result<UntapStepPlan, EngineFault> {
        let plan = self.untap_step_plan_for(Some(in_flight))?;
        // The pending queue was chosen before this cursor was exported. A
        // recipient root can assign different object IDs, so its freshly
        // sorted source order need not equal the original queue order. The
        // queue must still name distinct eligible sources; completed sources
        // are their complement.
        let mut pending = Vec::with_capacity(progress.remaining.len().saturating_add(1));
        pending.push(target);
        pending.extend_from_slice(&progress.remaining);
        pending.sort_unstable();
        if pending.windows(2).any(|pair| pair[0] == pair[1])
            || pending
                .iter()
                .any(|source| !plan.optional_sources.contains(source))
            || progress
                .kept_tapped
                .windows(2)
                .any(|pair| pair[0] >= pair[1])
            || progress
                .kept_tapped
                .iter()
                .any(|source| !plan.optional_sources.contains(source) || pending.contains(source))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let UntapSelectionProgress::Complete(chosen) =
            self.untap_selection_progress(&plan, progress.constrained_choices.clone())?
        else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if chosen != progress.constrained_choices {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        Ok(plan)
    }
}
