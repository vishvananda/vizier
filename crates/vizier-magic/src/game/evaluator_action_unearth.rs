fn evaluate_unearth(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [source, destination, controller, ability] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Unearth));
    };
    effects.push(ProgramEffect::RelocateObject {
        target: target_value(registers, source.index)?.clone(),
        destination: region_value(registers, destination.index)?,
        controller: player_value(registers, controller.index)?,
        followups: super::RelocationEffects {
            tapped: false,
            attacking: None,
            chooses_attacked: false,
            granted: None,
            exile_on_departure: true,
            counter_change: None,
            unearth: Some(ability_value(registers, ability.index)?),
            suspect: false,
        },
    });
    Ok(())
}
