//! Decode the mandatory pair and its actor without preparing any moves.
use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, player_value,
};
use crate::state::SimultaneousSacrificeInstruction;
use vizier_content_magic::simultaneous_sacrifice::{
    SacrificeDomain, SacrificePair, SacrificeScope,
};
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    maximum: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let unsupported = EvaluationError::UnsupportedAction(ActionKind::SimultaneousSacrifice);
    let [player, scope, first, second] = inputs else {
        return Err(unsupported);
    };
    let scope = SacrificeScope::from_tag(int_value(registers, scope.index)?)
        .ok_or_else(|| unsupported.clone())?;
    let first = SacrificeDomain::from_tag(int_value(registers, first.index)?)
        .ok_or_else(|| unsupported.clone())?;
    let second =
        SacrificeDomain::from_tag(int_value(registers, second.index)?).ok_or(unsupported)?;
    let pair = SacrificePair {
        scope,
        domains: [first, second],
    };
    pair.role_count().ok_or(EvaluationError::UnsupportedAction(
        ActionKind::SimultaneousSacrifice,
    ))?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::SimultaneousSacrifice(SimultaneousSacrificeInstruction {
            player: player_value(registers, player.index)?,
            pair,
            maximum,
            preparation: None,
        }),
    ));
    Ok(())
}
