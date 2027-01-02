use vizier_rules::{ActionKind, Register, ValueType};

use super::{
    EvaluationError, ProgramEffect, RegisterFile, int_value, object_set_value, target_set_value,
    target_value,
};
use crate::payloads::PowerDamageSources;
use crate::state::{ObjectReference, TargetRef};

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    match kind {
        ActionKind::Fight => Some(super::fight::evaluate(inputs, registers, effects)),
        ActionKind::ApplySourcePowerDamageToTarget => {
            Some(from_each_target(inputs, registers, item_bound, effects))
        }
        ActionKind::ApplySourceAmountDamageToTarget => {
            Some(from_each_amount(inputs, registers, item_bound, effects))
        }
        ActionKind::ApplyObjectPowerDamageToSelf => Some(from_each_object_to_itself(
            inputs, registers, item_bound, effects,
        )),
        ActionKind::ApplySourceAmountDamageToController => Some(from_each_to_its_controller(
            inputs, registers, item_bound, effects,
        )),
        ActionKind::DealSacrificedPowerDamageAndExile => {
            Some(super::evaluate_sacrificed_creatures_power_damage_and_exile(
                inputs, registers, item_bound, effects,
            ))
        }
        _ => None,
    }
}

fn from_each_target(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [sources, recipient] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ApplySourcePowerDamageToTarget,
        ));
    };
    to_target(*sources, *recipient, None, registers, item_bound, effects)
}

/// Each dealer deals the same amount, which the program computed once.
fn from_each_amount(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [sources, recipient, amount] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ApplySourceAmountDamageToTarget,
        ));
    };
    let amount = int_value(registers, amount.index)?;
    to_target(
        *sources,
        *recipient,
        Some(amount),
        registers,
        item_bound,
        effects,
    )
}

fn to_target(
    sources: Register,
    recipient: Register,
    amount: Option<i64>,
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let sources = dealers(sources, registers)?;
    check_bound(sources.len(), item_bound)?;
    if !sources.is_empty() {
        effects.push(ProgramEffect::DamageFromEach(
            PowerDamageSources::ToTarget {
                sources,
                recipient: target_value(registers, recipient.index)?.clone(),
                amount,
            },
        ));
    }
    Ok(())
}

/// The dealers are an announced group, or permanents that the instruction
/// reads as it is performed.
fn dealers(sources: Register, registers: &RegisterFile) -> Result<Vec<TargetRef>, EvaluationError> {
    if sources.value_type != ValueType::ObjectSet {
        return Ok(target_set_value(registers, sources.index)?.to_vec());
    }
    object_set_value(registers, sources.index)?
        .iter()
        .map(|reference| match reference {
            ObjectReference::Live(object) => Ok(TargetRef::Object(*object)),
            ObjectReference::LastKnown(_) => Err(EvaluationError::UnsupportedAction(
                ActionKind::ApplySourcePowerDamageToTarget,
            )),
        })
        .collect()
}

fn from_each_object_to_itself(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [sources] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ApplyObjectPowerDamageToSelf,
        ));
    };
    let sources = object_set_value(registers, sources.index)?;
    check_bound(sources.len(), item_bound)?;
    if !sources.is_empty() {
        effects.push(ProgramEffect::DamageFromEach(
            PowerDamageSources::ToThemselves(sources.to_vec()),
        ));
    }
    Ok(())
}

fn from_each_to_its_controller(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [sources, amount] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ApplySourceAmountDamageToController,
        ));
    };
    let sources = object_set_value(registers, sources.index)?;
    check_bound(sources.len(), item_bound)?;
    let amount = int_value(registers, amount.index)?;
    if !sources.is_empty() {
        effects.push(ProgramEffect::DamageFromEach(
            PowerDamageSources::ToControllers {
                sources: sources.to_vec(),
                amount,
            },
        ));
    }
    Ok(())
}

fn check_bound(actual: usize, maximum: u16) -> Result<(), EvaluationError> {
    if actual > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded { actual, maximum });
    }
    Ok(())
}
