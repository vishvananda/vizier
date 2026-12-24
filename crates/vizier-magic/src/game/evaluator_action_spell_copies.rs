use super::super::token_definition_value;
use super::{
    ActionKind, EvaluationError, ProgramEffect, Register, RegisterFile, bool_value, int_value,
    object_value, player_value,
};
pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let unsupported = EvaluationError::UnsupportedAction(ActionKind::CopyStackObject);
    let [source, count, options @ ..] = inputs else {
        return Err(unsupported);
    };
    let (retarget, controller, exceptions, permanent_only) = match options {
        [] => (None, None, None, None),
        [retarget] => (Some(retarget), None, None, None),
        [retarget, controller] => (Some(retarget), Some(controller), None, None),
        [retarget, controller, exceptions] => {
            (Some(retarget), Some(controller), Some(exceptions), None)
        }
        [retarget, controller, exceptions, permanent_only] => (
            Some(retarget),
            Some(controller),
            Some(exceptions),
            Some(permanent_only),
        ),
        [_, _, _, _, _, ..] => return Err(unsupported),
    };
    let permanent_exceptions = match permanent_only {
        Some(register) => bool_value(registers, register.index)?,
        None => false,
    };
    let may_choose_new_targets = match retarget {
        Some(register) => bool_value(registers, register.index)?,
        None => true,
    };
    let controller = controller
        .map(|register| player_value(registers, register.index))
        .transpose()?;
    let exceptions = exceptions
        .map(|register| token_definition_value(registers, register.index))
        .transpose()?;
    let count = int_value(registers, count.index)?;
    let count = u16::try_from(count)
        .ok()
        .filter(|n| *n <= item_bound)
        .ok_or(EvaluationError::UnsupportedAction(
            ActionKind::CopyStackObject,
        ))?;
    effects.push(ProgramEffect::CopyStackObject {
        loyalty_x: kind == ActionKind::CasualtyLoyaltyCopy,
        source: object_value(registers, source.index)?.clone(),
        count,
        may_choose_new_targets,
        controller,
        exceptions,
        permanent_exceptions,
    });
    Ok(())
}

/// The object, the player who controls the copies, then the named recipients
/// and the definition of the exceptions.
pub(super) fn evaluate_for_each(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let unsupported = EvaluationError::UnsupportedAction(ActionKind::CopyStackObjectForEach);
    let [source, copier, every, options @ ..] = inputs else {
        return Err(unsupported);
    };
    let (named, exceptions) = match options {
        [] => (None, None),
        [named] => (Some(named), None),
        [named, exceptions] => (Some(named), Some(exceptions)),
        [_, _, _, ..] => return Err(unsupported),
    };
    // Every legal recipient, or the named ones.
    if bool_value(registers, every.index)? == named.is_some() {
        return Err(unsupported);
    }
    effects.push(ProgramEffect::CopyStackObjectForEach {
        source: object_value(registers, source.index)?.clone(),
        copier: Some(player_value(registers, copier.index)?),
        named: named
            .map(|register| {
                super::super::object_set_value(registers, register.index).map(<[_]>::to_vec)
            })
            .transpose()?,
        exceptions: exceptions
            .map(|register| token_definition_value(registers, register.index))
            .transpose()?,
    });
    Ok(())
}
