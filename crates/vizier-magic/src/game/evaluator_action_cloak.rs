//! One action expands into the existing canonical entry or choice procedure.
use super::super::{
    ActionKind, CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile,
    object_set_value, player_value,
};
use vizier_rules::CloakProcedure;

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let invalid = || EvaluationError::UnsupportedAction(ActionKind::Cloak);
    let [objects, player, mode, amount, tapped] = inputs else {
        return Err(invalid());
    };
    let procedure = CloakProcedure::from_tag(super::super::int_value(registers, mode.index)?)
        .ok_or_else(invalid)?;
    let raw = super::super::int_value(registers, amount.index)?;
    let amount = u16::try_from(raw).map_err(|_| EvaluationError::InvalidActionCount(raw))?;
    let tapped = super::super::bool_value(registers, tapped.index)?;
    if !procedure.valid_operands(amount, bound, tapped) {
        return Err(invalid());
    }
    let player = player_value(registers, player.index)?;
    let objects = object_set_value(registers, objects.index)?;
    let effect = match procedure {
        CloakProcedure::Cards if objects.len() <= usize::from(bound) => {
            CoreActionEffect::ManifestCards {
                tapped: false,
                under_owner: false,
                rule: crate::game::cloak::CLOAK_FACE_DOWN,
                objects: objects.to_vec(),
                controller: player,
            }
        }
        CloakProcedure::TargetAndLibrary if objects.len() == 1 => {
            let crate::state::ObjectReference::Live(object) = objects[0] else {
                return Err(invalid());
            };
            CoreActionEffect::CloakTargetAndLibrary {
                target: crate::state::TargetRef::Object(object),
                player,
                count: amount,
                tapped,
            }
        }
        CloakProcedure::Hand if objects.is_empty() => CoreActionEffect::CloakFromHand { player },
        CloakProcedure::InspectedLibraryTop if objects.is_empty() => {
            CoreActionEffect::CloakFromInspectedLibraryTop {
                player,
                look: bound,
                take: amount,
            }
        }
        CloakProcedure::ManifestPile if objects.len() <= usize::from(bound) => {
            CoreActionEffect::ManifestPile {
                objects: objects.to_vec(),
                player,
            }
        }
        CloakProcedure::DisguiseSubset if objects.is_empty() => {
            CoreActionEffect::CloakDisguiseSubset { player }
        }
        _ => return Err(invalid()),
    };
    effects.push(ProgramEffect::CoreAction(effect));
    Ok(())
}
