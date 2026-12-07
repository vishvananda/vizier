use vizier_rules::{ActionKind, Register};

use super::{
    EvaluationError, ProgramEffect, RegisterFile, object_set_value, target_set_value, target_value,
};
use crate::game::damage::PowerDamageSources;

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
        ActionKind::ApplyObjectPowerDamageToSelf => Some(from_each_object_to_itself(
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
    let sources = target_set_value(registers, sources.index)?;
    check_bound(sources.len(), item_bound)?;
    if !sources.is_empty() {
        effects.push(ProgramEffect::DamageFromEach(
            PowerDamageSources::ToTarget {
                sources: sources.to_vec(),
                recipient: target_value(registers, recipient.index)?.clone(),
            },
        ));
    }
    Ok(())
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

fn check_bound(actual: usize, maximum: u16) -> Result<(), EvaluationError> {
    if actual > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded { actual, maximum });
    }
    Ok(())
}
