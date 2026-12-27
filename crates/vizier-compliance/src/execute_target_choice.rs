#[cfg(test)]
#[path = "execute_target_list_choice_tests.rs"]
mod list_choice_tests;
#[cfg(test)]
pub(crate) use list_choice_tests::assert_bounded_target_list_contract;

use vizier_core::PlayerId;
use vizier_magic::{MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{
    ActionStatus, Driver, acts_for, answered, object_choice::choice_source_matches,
    primitive_outcome, taken_over,
};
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
        pending: &vizier_magic::PendingTargetDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        if !acts_for(engine, pending.authority, actor) {
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        let occurrence = usize::try_from(action.occurrence)
            .map_err(|_| ComplianceError::invalid("target choice occurrence is too large"))?;
        let Some(_) = pending.groups.get(occurrence) else {
            return Err(ComplianceError::invalid(
                "target choice group is out of range",
            ));
        };
        let declared_source = self.object(engine, &action.source)?;
        if !choice_source_matches(engine, pending.spell, declared_source) {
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
            return Ok(ActionStatus::Rejected(
                "target group has already been answered".to_owned(),
            ));
        }
        selections.extend(selection);
        if selections.len() != pending.groups.len() {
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
            return primitive_outcome(&outcome);
        }
        if let MagicOutcome::SuspendedPayment(payment) = &outcome {
            if self.hands_over(engine, payment, false) {
                self.settle_after_payment = self.settle_after_target_choice;
                self.settle_after_target_choice = false;
                return Ok(ActionStatus::Suspended);
            }
            let meta = Self::decision_meta(engine, payment.authority, payment.player, command_id);
            let command = MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            };
            outcome = self.submit(engine, meta, command)?;
        }
        // A target or player answer can ask further, for one more group, a
        // value or objects.
        let status = answered(engine, &outcome, next)?;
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
        pending: &vizier_magic::PendingTargetDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        if !acts_for(engine, pending.authority, actor) {
            return Ok(ActionStatus::Rejected(
                "cancel actor is not the decision authority".to_owned(),
            ));
        }
        self.settle_after_target_choice = false;
        self.staged_target_choices = None;
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("target choice lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            pending.cancel(),
        )?;
        taken_over(engine, &outcome)
    }
}
