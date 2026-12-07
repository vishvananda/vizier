// The interpreter emits a shared, choice-bearing clash instruction.

fn evaluate_clash(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, repeat] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Clash));
    };
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Clash {
        player: player_value(registers, player.index)?,
        repeat_process: bool_value(registers, repeat.index)?,
    }));
    Ok(())
}
