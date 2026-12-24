// The interpreter emits a shared, choice-bearing clash instruction.

fn evaluate_clash(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let ([player, repeat], opponent) = match inputs {
        [player, repeat] => ([player, repeat], None),
        [player, repeat, opponent] => ([player, repeat], Some(opponent)),
        _ => return Err(EvaluationError::UnsupportedAction(ActionKind::Clash)),
    };
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Clash {
        player: player_value(registers, player.index)?,
        repeat_process: bool_value(registers, repeat.index)?,
        opponent: opponent
            .map(|opponent| player_value(registers, opponent.index))
            .transpose()?,
    }));
    Ok(())
}
