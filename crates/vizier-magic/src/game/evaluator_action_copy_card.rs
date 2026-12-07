//! Explicit card-copy casting requests keep neutral copying out of native operations.
use super::super::{
    EvaluationError, ProgramEffect, RegisterFile, object_value, player_value, target_value,
};
use vizier_rules::{ActionKind, Register};
pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    if kind != ActionKind::CardCopyCast {
        return None;
    }
    Some((|| {
        let [target, player, source] = inputs else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        effects.push(ProgramEffect::CopyCardCast {
            player: player_value(registers, player.index)?,
            target: target_value(registers, target.index)?.clone(),
            source: object_value(registers, source.index)?.clone(),
        });
        Ok(())
    })())
}
