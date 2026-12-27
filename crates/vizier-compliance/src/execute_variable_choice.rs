use std::collections::BTreeMap;

use vizier_core::{CheckedI64, PlayerId};
use vizier_magic::state::VariableId;
use vizier_magic::{MagicCommand, MagicEngine, VariableSelection};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{
    ActionStatus, Driver, acts_for, answered, object_choice::choice_source_matches, taken_over,
};
use crate::ComplianceError;

impl Driver {
    pub(super) fn choose_variables(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::ChooseVariablesAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let Some(pending) = engine.pending_variable_decision() else {
            return Err(ComplianceError::invalid(
                "variable action has no pending decision",
            ));
        };
        if !acts_for(engine, pending.authority, actor) {
            return Ok(ActionStatus::Rejected(
                "variable actor is not the decision authority".to_owned(),
            ));
        }
        if action.variables.len() != pending.variables.len() {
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
        answered(engine, &outcome, next)
    }

    pub(super) fn choose_integer(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
        pending: &vizier_magic::PendingVariableDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        if !acts_for(engine, pending.authority, actor) {
            return Ok(ActionStatus::Rejected(
                "variable actor is not the decision authority".to_owned(),
            ));
        }
        if action.occurrence != 0 {
            return Err(ComplianceError::invalid(
                "integer choice currently requires occurrence zero",
            ));
        }
        let declared_source = self.object(engine, &action.source)?;
        if !choice_source_matches(engine, pending.spell, declared_source) {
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
        pending: &vizier_magic::PendingVariableDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        if !acts_for(engine, pending.authority, actor) {
            return Ok(ActionStatus::Rejected(
                "variable actor is not the decision authority".to_owned(),
            ));
        }
        let command_id = engine.pending_command_id().ok_or_else(|| {
            ComplianceError::fault("variable cancellation lost its suspended command")
        })?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            pending.cancel(),
        )?;
        taken_over(engine, &outcome)
    }

    fn submit_variable(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        pending: &vizier_magic::PendingVariableDecision,
        variable: vizier_magic::state::VariableId,
        value: CheckedI64,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let Some(command) = pending.choose(variable, value) else {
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
        answered(engine, &outcome, next)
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
