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
