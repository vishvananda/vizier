#[cfg(test)]
#[path = "execute_target_list_choice_tests.rs"]
mod list_choice_tests;
#[cfg(test)]
pub(crate) use list_choice_tests::assert_bounded_target_list_contract;

use vizier_core::PlayerId;
use vizier_magic::{MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, Driver, object_choice::choice_source_matches, outcome_status};
use crate::ComplianceError;

#[path = "execute_target_selection.rs"]
mod selection;

impl Driver {
    pub(super) fn choose_target(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self.pending_target_choice.take().ok_or_else(|| {
            ComplianceError::invalid("general choice action has no pending target choice")
        })?;
        if pending.authority != actor {
            self.pending_target_choice = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        let occurrence = usize::try_from(action.occurrence)
            .map_err(|_| ComplianceError::invalid("target choice occurrence is too large"))?;
        let Some(_) = pending.groups.get(occurrence) else {
            self.pending_target_choice = Some(pending);
            return Err(ComplianceError::invalid(
                "target choice group is out of range",
            ));
        };
        let declared_source = self.object(engine, &action.source)?;
        if !choice_source_matches(engine, pending.spell, declared_source) {
            self.pending_target_choice = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice source does not match the pending subject".to_owned(),
            ));
        }
        let selection = selection::selections(
            self,
            engine,
            &pending.groups,
            occurrence,
            action.value.as_ref(),
        )?;
        let Some(selection) = selection else {
            self.pending_target_choice = Some(pending);
            return Ok(ActionStatus::Rejected(
                "chosen target is not eligible".to_owned(),
            ));
        };
        let (_, selections) = self
            .staged_target_choices
            .get_or_insert_with(|| (pending.id, Vec::new()));
        if selections.iter().any(|value| {
            selection
                .iter()
                .any(|answer| value.group_id == answer.group_id)
        }) {
            self.pending_target_choice = Some(pending);
            return Ok(ActionStatus::Rejected(
                "target group has already been answered".to_owned(),
            ));
        }
        selections.extend(selection);
        if selections.len() != pending.groups.len() {
            self.pending_target_choice = Some(pending);
            return Ok(ActionStatus::Suspended);
        }
        let (_, groups) = self
            .staged_target_choices
            .take()
            .expect("staged target selections");
        let command = MagicCommand::ChooseTargets {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            groups,
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("target choice lost its suspended command"))?;
        let mut outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        if matches!(next, Some(proto::action::Kind::Concede(_)))
            || matches!(outcome, MagicOutcome::SuspendedVariables(_))
        {
            return self.primitive_outcome(outcome);
        }
        if matches!(
            outcome,
            MagicOutcome::Suspended(_) | MagicOutcome::SuspendedModes(_)
        ) {
            return self.value_choice_outcome(outcome, next);
        }
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            if self.hands_over(engine, &payment, false) {
                self.pending_payment = Some(payment);
                self.settle_after_payment = self.settle_after_target_choice;
                self.settle_after_target_choice = false;
                return Ok(ActionStatus::Suspended);
            }
            outcome = self.submit(
                engine,
                Self::decision_meta(engine, payment.authority, payment.player, command_id),
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                },
            )?;
        }
        let object_choice = if let MagicOutcome::SuspendedObjectChoice(choice) = &outcome {
            Some(choice.clone())
        } else if matches!(outcome, MagicOutcome::Committed(_)) {
            engine.pending_object_choice_decision()
        } else {
            None
        };
        if let Some(choice) = object_choice {
            if !matches!(
                next,
                Some(
                    proto::action::Kind::Choose(_)
                        | proto::action::Kind::CancelDecision(_)
                        | proto::action::Kind::ChoosePayment(_)
                )
            ) {
                return Err(ComplianceError::invalid(
                    "target choice suspended for an object choice with no following choice action",
                ));
            }
            self.pending_object_choice = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        // A player/target answer can expose the next evaluated group or value.
        if matches!(
            outcome,
            MagicOutcome::SuspendedObjectGroup(_) | MagicOutcome::SuspendedValueChoice(_)
        ) && matches!(next, Some(proto::action::Kind::Choose(_)))
        {
            return self.primitive_outcome(outcome);
        }
        let status = outcome_status(&outcome)?;
        if matches!(status, ActionStatus::Committed)
            && self.suspend_for_committed_target_choice(engine, next)?
        {
            return Ok(ActionStatus::Suspended);
        }
        if self.settle_after_target_choice {
            match &status {
                ActionStatus::Committed => {
                    self.settle_after_target_choice = false;
                    self.settle_stack(engine)?;
                }
                ActionStatus::Cancelled => self.settle_after_target_choice = false,
                ActionStatus::Suspended | ActionStatus::Rejected(_) => {}
            }
        }
        Ok(status)
    }

    pub(super) fn cancel_target_choice(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self.pending_target_choice.take().ok_or_else(|| {
            ComplianceError::invalid("cancel decision has no pending target choice")
        })?;
        if pending.authority != actor {
            self.pending_target_choice = Some(pending);
            return Ok(ActionStatus::Rejected(
                "cancel actor is not the decision authority".to_owned(),
            ));
        }
        self.settle_after_target_choice = false;
        self.staged_target_choices = None;
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("target choice lost its suspended command"))?;
        outcome_status(&self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            pending.cancel(),
        )?)
    }
}
