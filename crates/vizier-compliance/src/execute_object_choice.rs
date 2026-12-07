use vizier_core::PlayerId;
use vizier_magic::MagicEngine;
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, Driver, outcome_status};
use crate::ComplianceError;

impl Driver {
    pub(super) fn cancel_object_choice(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self
            .pending_object_choice
            .take()
            .ok_or_else(|| ComplianceError::invalid("no pending object choice"))?;
        if pending.authority != actor {
            self.pending_object_choice = Some(pending);
            return Ok(ActionStatus::Rejected(
                "cancel actor is not the decision authority".to_owned(),
            ));
        }
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("object choice lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            pending.cancel(),
        )?;
        if let vizier_magic::MagicOutcome::SuspendedObjectChoice(choice) = outcome {
            if !matches!(
                next,
                Some(proto::action::Kind::Choose(_) | proto::action::Kind::CancelDecision(_))
            ) {
                return Err(ComplianceError::invalid(
                    "cancel advanced to another object choice with no following choice action",
                ));
            }
            self.pending_object_choice = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let vizier_magic::MagicOutcome::SuspendedPayment(payment) = outcome {
            self.pending_payment = Some(payment);
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, vizier_magic::MagicOutcome::Committed(_))
            && let Some(choice) = engine.pending_object_choice_decision()
        {
            if !matches!(
                next,
                Some(proto::action::Kind::Choose(_) | proto::action::Kind::CancelDecision(_))
            ) {
                return Err(ComplianceError::invalid(
                    "object-choice boundary committed another choice with no following choice action",
                ));
            }
            self.pending_object_choice = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, vizier_magic::MagicOutcome::Committed(_))
            && let Some(payment) = engine.pending_payment()
        {
            self.pending_payment = Some(payment);
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, vizier_magic::MagicOutcome::Committed(_)) {
            return self.defer_pending_trigger_target(engine, next);
        }
        outcome_status(&outcome)
    }

    pub(super) fn choose_object(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self.pending_object_choice.take().ok_or_else(|| {
            ComplianceError::invalid("general choice action has no pending object choice")
        })?;
        if pending.authority != actor {
            self.pending_object_choice = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        if action.occurrence != 0 {
            self.pending_object_choice = Some(pending);
            return Err(ComplianceError::invalid(
                "object choice currently requires occurrence zero",
            ));
        }
        let declared_source = self.object(engine, &action.source)?;
        if !choice_source_matches(engine, pending.source, declared_source) {
            self.pending_object_choice = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice source does not match the pending instruction".to_owned(),
            ));
        }
        if matches!(
            action.value.as_ref().and_then(|value| value.kind.as_ref()),
            Some(proto::value::Kind::List(list)) if list.values.is_empty()
        ) {
            self.pending_object_choice = Some(pending);
            return self.cancel_object_choice(engine, actor, next);
        }
        let value = action.value.as_ref().and_then(|value| value.kind.as_ref());
        let requested = match value {
            Some(proto::value::Kind::Object(alias)) => self.object(engine, alias)?,
            Some(proto::value::Kind::Integer(ordinal)) => usize::try_from(*ordinal)
                .ok()
                .and_then(|index| index.checked_sub(1))
                .and_then(|index| pending.candidates.get(index))
                .copied()
                .ok_or_else(|| ComplianceError::invalid("object choice ordinal is out of range"))?,
            _ => {
                return Err(ComplianceError::invalid(
                    "object choice requires an object or one-based candidate ordinal",
                ));
            }
        };
        let object = accepted_source_candidate(engine, &pending, declared_source, requested)
            .unwrap_or(requested);
        let Some(command) = pending.choose(object) else {
            self.pending_object_choice = Some(pending);
            return Ok(ActionStatus::Rejected(
                "chosen object is not eligible".to_owned(),
            ));
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("object choice lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        if matches!(
            outcome,
            vizier_magic::MagicOutcome::SuspendedTapState(_)
                | vizier_magic::MagicOutcome::SuspendedBasicLandType(_)
                | vizier_magic::MagicOutcome::SuspendedReplacement(_)
        ) {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "object choice suspended for another decision with no following choice action",
                ));
            }
            return self.primitive_outcome(outcome);
        }
        if let vizier_magic::MagicOutcome::SuspendedObjectChoice(choice) = outcome {
            if !matches!(
                next,
                Some(proto::action::Kind::Choose(_) | proto::action::Kind::CancelDecision(_))
            ) {
                return Err(ComplianceError::invalid(
                    "object choice suspended for another choice with no following choice action",
                ));
            }
            self.pending_object_choice = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let vizier_magic::MagicOutcome::SuspendedPayment(payment) = outcome {
            self.pending_payment = Some(payment);
            return Ok(ActionStatus::Suspended);
        }
        if let vizier_magic::MagicOutcome::SuspendedObjectGroup(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "object choice suspended for an object group with no following choice action",
                ));
            }
            self.pending_object_group = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let vizier_magic::MagicOutcome::SuspendedValueChoice(choice) = outcome {
            self.pending_value = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, vizier_magic::MagicOutcome::Committed(_))
            && let Some(choice) = engine.pending_object_choice_decision()
        {
            if !matches!(
                next,
                Some(proto::action::Kind::Choose(_) | proto::action::Kind::CancelDecision(_))
            ) {
                return Err(ComplianceError::invalid(
                    "object-choice boundary committed another choice with no following choice action",
                ));
            }
            self.pending_object_choice = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, vizier_magic::MagicOutcome::Committed(_))
            && let Some(payment) = engine.pending_payment()
        {
            self.pending_payment = Some(payment);
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, vizier_magic::MagicOutcome::Committed(_))
            && let Some(choice) = engine.pending_object_group_decision()
        {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "object-choice boundary committed an object group with no following choice action",
                ));
            }
            self.pending_object_group = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, vizier_magic::MagicOutcome::Committed(_))
            && let Some(choice) = engine.pending_value_decision()
        {
            self.pending_value = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, vizier_magic::MagicOutcome::Committed(_)) {
            return self.defer_pending_trigger_target(engine, next);
        }
        self.value_choice_outcome(outcome, next)
    }
}

fn accepted_source_candidate(
    engine: &MagicEngine,
    pending: &vizier_magic::PendingObjectChoiceDecision,
    declared_source: vizier_core::ObjectId,
    requested: vizier_core::ObjectId,
) -> Option<vizier_core::ObjectId> {
    // Optional instructions can offer their resolving stack object as a
    // finish/accept marker alongside ordinary candidates (for example surveil).
    // The portable source alias names the permanent for a stack ability.
    (pending.candidates.contains(&pending.source) && requested == declared_source)
        .then_some(())
        .filter(|()| choice_source_matches(engine, pending.source, requested))
        .map(|()| pending.source)
}

pub(super) fn choice_source_matches(
    engine: &MagicEngine,
    stack_object: vizier_core::ObjectId,
    declared_source: vizier_core::ObjectId,
) -> bool {
    stack_object == declared_source
        || engine.resolution_choice_source_matches(stack_object, declared_source)
}

impl Driver {
    pub(super) fn suspend_for_committed_target_choice(
        &mut self,
        engine: &MagicEngine,
        next: Option<&proto::action::Kind>,
    ) -> Result<bool, ComplianceError> {
        let Some(choice) = engine.pending_target_decision() else {
            return Ok(false);
        };
        if !matches!(next, Some(proto::action::Kind::Choose(_))) {
            return Err(ComplianceError::invalid(
                "committed command opened targets with no following choice action",
            ));
        }
        self.pending_target_choice = Some(choice);
        Ok(true)
    }

    /// Retains the object choice a committed priority pass left open. The
    /// next action must answer it.
    pub(super) fn suspend_for_committed_object_choice(
        &mut self,
        engine: &MagicEngine,
        next: Option<&proto::action::Kind>,
    ) -> Result<bool, ComplianceError> {
        let Some(choice) = engine.pending_object_choice_decision() else {
            return Ok(false);
        };
        if !matches!(
            next,
            Some(
                proto::action::Kind::Choose(_)
                    | proto::action::Kind::CancelDecision(_)
                    | proto::action::Kind::ChoosePayment(_)
            )
        ) {
            return Err(ComplianceError::invalid(
                "priority pass committed an object choice with no following choice action",
            ));
        }
        self.pending_object_choice = Some(choice);
        Ok(true)
    }

    /// Retains the target choice a trigger opened while combat settled.
    pub(super) fn retain_combat_settlement_target_choice(
        &mut self,
        engine: &MagicEngine,
        next: Option<&proto::action::Kind>,
    ) -> Result<(), ComplianceError> {
        let Some(choice) = engine.pending_target_decision() else {
            return Ok(());
        };
        if !matches!(
            next,
            Some(proto::action::Kind::Choose(_) | proto::action::Kind::CancelDecision(_))
        ) {
            return Err(ComplianceError::invalid(
                "combat settlement suspended for targets with no following choice action",
            ));
        }
        self.pending_target_choice = Some(choice);
        Ok(())
    }
}
