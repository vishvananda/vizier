//! Bound scalar selection lists before converting them into typed root actions.
use super::{GameInt, SimulationActionKind, VariableId, WireError, check_count, wire};

pub(super) fn variables(value: wire::VariablesAction) -> Result<SimulationActionKind, WireError> {
    check_count(value.variables.len())?;
    Ok(SimulationActionKind::ChooseVariables(
        value
            .variables
            .into_iter()
            .map(|choice| (VariableId(choice.variable), GameInt::new(choice.value)))
            .collect(),
    ))
}
