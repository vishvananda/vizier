fn push_random_discard_effect(
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
    player: Register,
    count: Register,
) -> Result<(), EvaluationError> {
    let count = int_value(registers, count.index)?;
    if count < 0 {
        return Err(EvaluationError::InvalidDiscardCount(count));
    }
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::DiscardRandom {
        player: player_value(registers, player.index)?,
        count,
    }));
    Ok(())
}

fn bool_value(registers: &RegisterFile, register: u16) -> Result<bool, EvaluationError> {
    let RuntimeValue::Bool(value) = require(registers, register, ValueType::Bool)? else {
        unreachable!("require checked the value type")
    };
    Ok(*value)
}

fn duration_value(
    registers: &RegisterFile,
    register: u16,
) -> Result<DurationKind, EvaluationError> {
    let RuntimeValue::Duration(value) = require(registers, register, ValueType::Duration)? else {
        unreachable!("require checked the value type")
    };
    Ok(value.clone())
}

fn evaluate_object_owner(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target, owner] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ChangeObjectOwner,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::ChangeObjectOwner {
            target: target_value(registers, target.index)?.clone(),
            owner: player_value(registers, owner.index)?,
        },
    ));
    Ok(())
}
