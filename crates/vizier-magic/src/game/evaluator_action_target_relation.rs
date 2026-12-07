use super::{ActionKind, EvaluationError, ProgramEffect, Register, RegisterFile, target_value};

pub(super) const fn is_target_relation_action(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::ReassignSpellTarget
            | ActionKind::AttachTargetToTarget
            | ActionKind::ReanimateTargetOnSourceHost
            | ActionKind::ReversibleAuraForm
            | ActionKind::AttachSourceToTarget
            | ActionKind::DetachSource
            | ActionKind::DetachAttachedObject
    )
}

pub(super) fn evaluate_target_relation(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    effects.push(match (kind, inputs) {
        (ActionKind::ReassignSpellTarget, [target]) => ProgramEffect::ReassignSpellTarget {
            target: target_value(registers, target.index)?.clone(),
        },
        (ActionKind::ReanimateTargetOnSourceHost, [attachment, source]) => {
            ProgramEffect::ReanimateTargetOnSourceHost {
                attachment: target_value(registers, attachment.index)?.clone(),
                source: super::object_value(registers, source.index)?.clone(),
            }
        }
        (ActionKind::AttachTargetToTarget, [attachment, target]) => {
            ProgramEffect::AttachTargetToTarget {
                attachment: target_value(registers, attachment.index)?.clone(),
                target: target_value(registers, target.index)?.clone(),
            }
        }
        (ActionKind::ReversibleAuraForm, [target, cost, enchant]) => {
            vizier_content_magic::mana_kind_from_program_tag(super::int_value(
                registers, cost.index,
            )?)
            .ok_or(EvaluationError::UnsupportedAction(kind))?;
            u32::try_from(super::int_value(registers, enchant.index)?)
                .map_err(|_| EvaluationError::UnsupportedAction(kind))?;
            ProgramEffect::ReversibleAuraForm {
                target: target_value(registers, target.index)?.clone(),
            }
        }
        (ActionKind::DetachSource, []) => ProgramEffect::DetachSource,
        (ActionKind::DetachAttachedObject, []) => ProgramEffect::DetachAttachedObject,
        (ActionKind::AttachSourceToTarget, [target]) => ProgramEffect::AttachSourceToTarget {
            target: target_value(registers, target.index)?.clone(),
        },
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    });
    Ok(())
}
