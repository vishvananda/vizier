//! Decode the shared counter-move actions without mutating game state.
use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, RuntimeValue, int_value,
    object_set_value, object_value, player_value, require, target_value,
};
use crate::state::{ObjectReference, TargetRef};
use vizier_rules::{ActionKind, Register, ValueType};

pub(super) fn evaluate(
    action: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if matches!(
        action,
        ActionKind::RemoveChosenCounters | ActionKind::MoveChosenCounters
    ) {
        return choose(action, inputs, registers, effects);
    }
    let [source, destination, counter, count] = inputs else {
        return Err(EvaluationError::UnsupportedAction(action));
    };
    let (destination, counter) = if action == ActionKind::TransferChosenCounters {
        let TargetRef::Object(object) = target_value(registers, destination.index)? else {
            return Err(EvaluationError::UnsupportedAction(action));
        };
        let RuntimeValue::CounterKind(kind) =
            require(registers, counter.index, ValueType::CounterKind)?
        else {
            return Err(EvaluationError::UnsupportedAction(action));
        };
        (ObjectReference::Live(*object), Some(*kind))
    } else {
        let tag = int_value(registers, counter.index)?;
        let kind = if tag == vizier_rules::EVERY_COUNTER_KIND {
            None
        } else {
            Some(
                crate::payloads::source_counter_kind_id_from_runtime_tag(tag)
                    .ok_or(EvaluationError::UnsupportedAction(action))?,
            )
        };
        (object_value(registers, destination.index)?.clone(), kind)
    };
    let count = int_value(registers, count.index)?;
    if count < 0 {
        return Err(EvaluationError::InvalidActionCount(count));
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::TransferCounters {
            source: target_value(registers, source.index)?.clone(),
            destination,
            counter,
            count,
        },
    ));
    Ok(())
}

pub(super) fn duplicate_departed(
    inputs: &[Register],
    registers: &RegisterFile,
    maximum: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [donor, destination] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::DuplicateDepartedCounters,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::DuplicateDepartedCounters {
            donor: object_value(registers, donor.index)?.clone(),
            destination: target_value(registers, destination.index)?.clone(),
            maximum,
        },
    ));
    Ok(())
}

pub(super) fn adjust_existing(
    inputs: &[Register],
    registers: &RegisterFile,
    maximum: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let invalid = EvaluationError::UnsupportedAction(ActionKind::AdjustExistingCounters);
    let [recipient, chooser] = inputs else {
        return Err(invalid);
    };
    let TargetRef::Object(target) = target_value(registers, recipient.index)? else {
        return Err(invalid);
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::AdjustExistingCounters(crate::state::CounterAdjustmentInstruction {
            target: *target,
            player: player_value(registers, chooser.index)?,
            maximum,
            current_kind: None,
            add: Vec::new(),
        }),
    ));
    Ok(())
}

pub(super) fn distribute(
    inputs: &[Register],
    registers: &RegisterFile,
    maximum: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let action = ActionKind::DistributeCountersAtResolution;
    let [chooser, candidates, counter, total] = inputs else {
        return Err(EvaluationError::UnsupportedAction(action));
    };
    let chooser = player_value(registers, chooser.index)?;
    let total = int_value(registers, total.index)?;
    if total < 0 {
        return Err(EvaluationError::InvalidActionCount(total));
    }
    let counter = crate::payloads::source_counter_kind_id_from_runtime_tag(int_value(
        registers,
        counter.index,
    )?)
    .ok_or(EvaluationError::UnsupportedAction(action))?;
    let candidates = object_set_value(registers, candidates.index)?;
    if candidates.len() > usize::from(maximum) {
        return Err(EvaluationError::UnsupportedAction(action));
    }
    let candidates = candidates
        .iter()
        .map(|reference| match reference {
            ObjectReference::Live(object) => Ok(*object),
            ObjectReference::LastKnown(_) => Err(EvaluationError::UnsupportedAction(action)),
        })
        .collect::<Result<_, _>>()?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::CounterDistribution(crate::state::CounterDistributionInstruction {
            chooser,
            counter,
            total,
            candidates,
        }),
    ));
    Ok(())
}

/// The bounds of a chosen removal or move. The holders are pruned to those
/// with counters as the choice starts.
fn choose(
    action: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let invalid = EvaluationError::UnsupportedAction(action);
    let (player, holders, destination, least, most) = if let [player, holders, least, most] = inputs
        && action == ActionKind::RemoveChosenCounters
    {
        (player, holders, None, least, most)
    } else if let [player, holders, destination, least, most] = inputs
        && action == ActionKind::MoveChosenCounters
    {
        let TargetRef::Object(object) = target_value(registers, destination.index)? else {
            return Err(invalid);
        };
        (player, holders, Some(*object), least, most)
    } else {
        return Err(invalid);
    };
    let holders = object_set_value(registers, holders.index)?;
    if holders.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(invalid);
    }
    let holders = holders
        .iter()
        .map(|reference| match reference {
            ObjectReference::Live(object) => Ok(*object),
            ObjectReference::LastKnown(_) => Err(EvaluationError::UnsupportedAction(action)),
        })
        .collect::<Result<_, _>>()?;
    // A number above what counters can reach asks for all of them.
    let bounded = |register: &Register| {
        int_value(registers, register.index)
            .map(|number| u32::try_from(number.max(0)).unwrap_or(u32::MAX))
    };
    let most = bounded(most)?;
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::CounterChoice(
        crate::state::CounterChoiceInstruction {
            player: player_value(registers, player.index)?,
            holders,
            destination,
            minimum: bounded(least)?.min(most),
            maximum: most,
            picks: Vec::new(),
        },
    )));
    Ok(())
}

pub(super) fn another_of_each(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [recipient] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::GiveAnotherOfEachCounter,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::GiveAnotherOfEachCounter {
            recipient: target_value(registers, recipient.index)?.clone(),
        },
    ));
    Ok(())
}
