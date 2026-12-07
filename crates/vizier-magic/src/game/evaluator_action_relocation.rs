//! Typed zone relocation and its optional entry and departure effects.

use crate::state::EvaluatedProposal;

use super::{
    ActionKind, CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile,
    ability_value, attachment_relocation, bool_value, int_value, player_value, region_value,
    target_value,
};

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if kind == ActionKind::PlaceTargetAtLibraryBottom {
        let [target, destination, controller] = inputs else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        effects.push(ProgramEffect::CoreAction(
            CoreActionEffect::PlaceTargetInLibrary {
                target: target_value(registers, target.index)?.clone(),
                destination: region_value(registers, destination.index)?,
                controller: player_value(registers, controller.index)?,
                edge: crate::state::LibraryEdge::Bottom,
            },
        ));
        return Ok(());
    }
    if kind == ActionKind::RelocateObject && inputs.len() == 10 {
        return attachment_relocation::evaluate(inputs, registers, effects);
    }
    let [
        target,
        destination,
        controller,
        ability,
        ordinal,
        grant,
        exile,
        remainder @ ..,
    ] = inputs
    else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    let target = target_value(registers, target.index)?.clone();
    let destination = region_value(registers, destination.index)?;
    let controller = player_value(registers, controller.index)?;
    let granted = bool_value(registers, grant.index)?
        .then(|| {
            Ok((
                ability_value(registers, ability.index)?,
                u32::try_from(int_value(registers, ordinal.index)?)
                    .map_err(|_| EvaluationError::UnsupportedAction(kind))?,
            ))
        })
        .transpose()?;
    let exile_on_departure = bool_value(registers, exile.index)?;
    let counter_change = match (kind, remainder) {
        (ActionKind::RelocateObject, []) => None,
        (ActionKind::CounteredObjectRelocation, [counter_kind, amount, enabled]) => {
            bool_value(registers, enabled.index)?
                .then(|| {
                    Ok((
                        int_value(registers, counter_kind.index)?,
                        int_value(registers, amount.index)?,
                    ))
                })
                .transpose()?
        }
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    };
    if kind == ActionKind::RelocateObject && granted.is_none() && !exile_on_departure {
        effects.push(ProgramEffect::Proposal(EvaluatedProposal::ZoneMove(
            crate::state::EvaluatedZoneMove::ordinary(target, destination, controller),
        )));
    } else {
        effects.push(ProgramEffect::RelocateObject {
            target,
            destination,
            controller,
            followups: super::super::RelocationEffects {
                attacking: None,
                granted,
                exile_on_departure,
                counter_change,
                unearth: None,
                suspect: false,
            },
        });
    }
    Ok(())
}
