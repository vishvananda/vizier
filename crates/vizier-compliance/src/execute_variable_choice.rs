use std::collections::BTreeMap;

use vizier_core::{CheckedI64, PlayerId};
use vizier_magic::state::VariableId;
use vizier_magic::{MagicCommand, MagicEngine, MagicOutcome, VariableSelection};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, Driver, object_choice::choice_source_matches, outcome_status};
use crate::ComplianceError;

impl Driver {
    pub(super) fn choose_variables(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::ChooseVariablesAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self.take_pending_variables()?;
        if pending.authority != actor {
            self.pending_variables = Some(pending);
            return Ok(ActionStatus::Rejected(
                "variable actor is not the decision authority".to_owned(),
            ));
        }
        if action.variables.len() != pending.variables.len() {
            self.pending_variables = Some(pending);
            return Err(ComplianceError::invalid(
                "variable action must assign every pending variable",
            ));
        }
        let selections = action
            .variables
            .iter()
            .map(|choice| {
                let variable = fixture_variable_id(&choice.variable).ok_or_else(|| {
                    ComplianceError::invalid("variable action supports X and Y only")
                })?;
                if choice.value < 0 {
                    return Err(ComplianceError::invalid(
                        "variable choice cannot be negative",
                    ));
                }
                Ok(VariableSelection {
                    variable,
                    value: CheckedI64::new(choice.value),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let supplied = selections
            .iter()
            .map(|selection| (selection.variable, selection.value))
            .collect::<BTreeMap<_, _>>();
        if supplied.len() != selections.len()
            || pending.variables.iter().any(|expected| {
                supplied
                    .get(&expected.id)
                    .is_none_or(|value| *value < expected.minimum || *value > expected.maximum)
            })
        {
            self.pending_variables = Some(pending);
            return Ok(ActionStatus::Rejected(
                "variable assignment is outside the pending instruction".to_owned(),
            ));
        }
        let command = MagicCommand::ChooseVariables {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            variables: selections,
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("variable lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            self.pending_payment = Some(payment);
            return Ok(ActionStatus::Suspended);
        }
        self.variable_choice_outcome(engine, outcome, next)
    }

    pub(super) fn choose_integer(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self.take_pending_variables()?;
        if pending.authority != actor {
            self.pending_variables = Some(pending);
            return Ok(ActionStatus::Rejected(
                "variable actor is not the decision authority".to_owned(),
            ));
        }
        if action.occurrence != 0 {
            self.pending_variables = Some(pending);
            return Err(ComplianceError::invalid(
                "integer choice currently requires occurrence zero",
            ));
        }
        let declared_source = self.object(engine, &action.source)?;
        if !choice_source_matches(engine, pending.spell, declared_source) {
            self.pending_variables = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice source does not match the pending instruction".to_owned(),
            ));
        }
        let value = action
            .value
            .as_ref()
            .and_then(|value| value.kind.as_ref())
            .and_then(|kind| match kind {
                proto::value::Kind::Integer(value) => Some(*value),
                _ => None,
            })
            .ok_or_else(|| ComplianceError::invalid("integer choice requires an integer value"))?;
        let [variable] = pending.variables.as_slice() else {
            self.pending_variables = Some(pending);
            return Err(ComplianceError::invalid(
                "integer choice requires exactly one pending scalar",
            ));
        };
        let variable = variable.id;
        self.submit_variable(
            engine,
            actor,
            pending,
            variable,
            CheckedI64::new(value),
            next,
        )
    }

    pub(super) fn cancel_variable_choice(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self.take_pending_variables()?;
        if pending.authority != actor {
            self.pending_variables = Some(pending);
            return Ok(ActionStatus::Rejected(
                "variable actor is not the decision authority".to_owned(),
            ));
        }
        let command_id = engine.pending_command_id().ok_or_else(|| {
            ComplianceError::fault("variable cancellation lost its suspended command")
        })?;
        outcome_status(&self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            pending.cancel(),
        )?)
    }

    fn take_pending_variables(
        &mut self,
    ) -> Result<vizier_magic::PendingVariableDecision, ComplianceError> {
        self.pending_variables
            .take()
            .ok_or_else(|| ComplianceError::invalid("variable action has no pending decision"))
    }

    fn submit_variable(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        pending: vizier_magic::PendingVariableDecision,
        variable: vizier_magic::state::VariableId,
        value: CheckedI64,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let Some(command) = pending.choose(variable, value) else {
            self.pending_variables = Some(pending);
            return Ok(ActionStatus::Rejected(
                "chosen variable is outside the allowed range".to_owned(),
            ));
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("variable lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            self.pending_payment = Some(payment);
            return Ok(ActionStatus::Suspended);
        }
        self.variable_choice_outcome(engine, outcome, next)
    }
}

pub(super) fn fixture_variable_id(variable: &str) -> Option<VariableId> {
    if variable.eq_ignore_ascii_case("x") {
        Some(VariableId(0))
    } else if variable.eq_ignore_ascii_case("y") {
        Some(VariableId(1))
    } else {
        None
    }
}
