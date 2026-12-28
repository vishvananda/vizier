use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, RuntimeValue, int_value,
    target_value,
};
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target, amount, ability, ordinal] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Earthbend));
    };
    let Some(RuntimeValue::Ability(return_ability)) = registers.get(ability.index) else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Earthbend));
    };
    let amount = u16::try_from(int_value(registers, amount.index)?)
        .map_err(|_| EvaluationError::UnsupportedAction(ActionKind::Earthbend))?;
    let return_ordinal = u32::try_from(int_value(registers, ordinal.index)?)
        .map_err(|_| EvaluationError::UnsupportedAction(ActionKind::Earthbend))?;
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Earthbend {
        target: target_value(registers, target.index)?.clone(),
        amount,
        return_ability: *return_ability,
        return_ordinal,
    }));
    Ok(())
}
