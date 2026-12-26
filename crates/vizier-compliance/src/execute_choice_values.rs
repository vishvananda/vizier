fn chosen_modes(
    choices: Option<&proto::ChoiceSet>,
) -> Result<Vec<vizier_magic::state::ModeId>, ComplianceError> {
    let modes = choices.map_or(&[][..], |choices| choices.mode_groups.as_slice());
    let [group] = modes else {
        return Err(ComplianceError::invalid(
            "modal cast requires exactly one mode group",
        ));
    };
    group
        .modes
        .iter()
        .map(|mode| match mode.kind {
            Some(proto::mode_ref::Kind::Ordinal(ordinal)) if ordinal != 0 => {
                Ok(vizier_magic::state::ModeId(ordinal))
            }
            _ => Err(ComplianceError::unsupported(
                "modal cast currently requires numeric mode ordinals",
            )),
        })
        .collect()
}

fn chosen_x(choices: Option<&proto::ChoiceSet>) -> Result<i64, ComplianceError> {
    let variables = choices.map_or(&[][..], |choices| choices.variables.as_slice());
    if variables.len() != 1 || !variables[0].variable.eq_ignore_ascii_case("x") {
        return Err(ComplianceError::invalid(
            "chosen-X cast requires exactly one `variable x` choice",
        ));
    }
    if variables[0].value < 0 {
        return Err(ComplianceError::invalid("chosen X cannot be negative"));
    }
    Ok(variables[0].value)
}

/// The one answer that names every number that a cast announces, such as X
/// and the Y beside it. `None` when a value is out of its range.
fn announced_variables(
    decision: &vizier_magic::PendingVariableDecision,
    choices: Option<&proto::ChoiceSet>,
) -> Result<Option<MagicCommand>, ComplianceError> {
    let named = choices.map_or(&[][..], |choices| choices.variables.as_slice());
    if named.len() != decision.variables.len() {
        return Err(ComplianceError::invalid(
            "cast must name every number that it announces",
        ));
    }
    let mut selections = Vec::with_capacity(named.len());
    for pending in &decision.variables {
        let value = named
            .iter()
            .find(|choice| {
                variable_choice::fixture_variable_id(&choice.variable) == Some(pending.id)
            })
            .ok_or_else(|| ComplianceError::invalid("cast omits an announced number"))?
            .value;
        let value = vizier_core::CheckedI64::new(value);
        if value < pending.minimum || value > pending.maximum {
            return Ok(None);
        }
        selections.push(vizier_magic::VariableSelection {
            variable: pending.id,
            value,
        });
    }
    Ok(Some(MagicCommand::ChooseVariables {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        variables: selections,
    }))
}
