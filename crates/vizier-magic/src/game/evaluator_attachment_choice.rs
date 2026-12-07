//! Evaluate the typed attachment choice and its graveyard-entry mode.
use super::{
    ActionKind, EvaluationError, ProgramEffect, Register, RegisterFile, object_set_value,
    object_value, player_value,
};

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let (player, source, candidates, optional) = match (kind, inputs) {
        (ActionKind::MayAttachObject, [player, source, candidates]) => {
            (*player, *source, *candidates, None)
        }
        (ActionKind::GraveyardAttachmentChoice, [player, source, candidates, optional]) => (
            *player,
            *source,
            *candidates,
            Some(super::super::bool_value(registers, optional.index)?),
        ),
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    };
    let candidates = object_set_value(registers, candidates.index)?;
    if candidates.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: candidates.len(),
            maximum: item_bound,
        });
    }
    let player = player_value(registers, player.index)?;
    let source = object_value(registers, source.index)?.clone();
    let candidates = candidates.to_vec();
    effects.push(if let Some(optional) = optional {
        ProgramEffect::GraveyardAttachmentChoice {
            player,
            source,
            candidates,
            optional,
        }
    } else {
        ProgramEffect::MayAttachObject {
            player,
            source,
            candidates,
        }
    });
    Ok(())
}
