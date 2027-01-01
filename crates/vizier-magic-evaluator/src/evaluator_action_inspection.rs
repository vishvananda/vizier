use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Register, ValueType};

use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, bool_value, int_value,
    object_set_value, player_value, target_value,
};

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    let result = match (kind, inputs) {
        (ActionKind::InspectObject, [viewer, target]) => (|| {
            Ok(CoreActionEffect::InspectObject {
                viewer: player_value(registers, viewer.index)?,
                target: target_value(registers, target.index)?.clone(),
            })
        })(),
        (ActionKind::InspectHand | ActionKind::InspectLibraryTop, [viewer, player, objects])
            if objects.value_type == ValueType::ObjectSet =>
        {
            (|| {
                let objects = object_set_value(registers, objects.index)?;
                if objects.len() > usize::from(item_bound) {
                    return Err(EvaluationError::SelectionBoundExceeded {
                        actual: objects.len(),
                        maximum: item_bound,
                    });
                }
                let viewer = player_value(registers, viewer.index)?;
                let player = player_value(registers, player.index)?;
                let objects = objects.to_vec();
                Ok(if kind == ActionKind::InspectHand {
                    CoreActionEffect::InspectHandObjects {
                        viewer,
                        player,
                        objects,
                    }
                } else {
                    CoreActionEffect::InspectLibraryObjects {
                        viewer,
                        player,
                        objects,
                    }
                })
            })()
        }
        (ActionKind::InspectHand, [viewer, player, random]) => (|| {
            Ok(CoreActionEffect::InspectHand {
                viewer: player_value(registers, viewer.index)?,
                player: player_value(registers, player.index)?,
                random_card: bool_value(registers, random.index)?,
            })
        })(),
        // A computed window can be empty. The player then looks at nothing.
        (ActionKind::InspectLibraryTop, [viewer, player, count]) => (|| {
            let count_value = int_value(registers, count.index)?;
            let Some(count) = u16::try_from(count_value)
                .ok()
                .filter(|count| *count <= MAXIMUM_BOUNDED_ITEMS)
            else {
                return Err(EvaluationError::InvalidActionCount(count_value));
            };
            Ok(CoreActionEffect::InspectLibraryTop {
                viewer: player_value(registers, viewer.index)?,
                player: player_value(registers, player.index)?,
                count,
            })
        })(),
        _ => return None,
    };
    Some(result.map(|result| effects.push(ProgramEffect::CoreAction(result))))
}
