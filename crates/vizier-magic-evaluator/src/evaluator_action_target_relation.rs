use super::{ActionKind, EvaluationError, ProgramEffect, Register, RegisterFile, target_value};
use vizier_content_magic::{RetargetChange, RetargetRule};

pub(super) const fn is_target_relation_action(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::RetargetStackObject
            | ActionKind::AttachTargetToTarget
            | ActionKind::ReanimateTargetOnSourceHost
            | ActionKind::ReversibleAuraForm
            | ActionKind::AttachSourceToTarget
            | ActionKind::AttachObjects
            | ActionKind::UnattachObjects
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
        (ActionKind::RetargetStackObject, [object, chooser, rule, named @ ..])
            if named.len() <= 1 =>
        {
            let operand = super::int_value(registers, rule.index)?;
            let rule = RetargetRule::from_operand(operand)
                // One target changes to the named object (rule 115.7b).
                // "Another creature" names the object to leave out.
                .filter(|rule| match rule.change {
                    RetargetChange::One => !named.is_empty(),
                    RetargetChange::MayKeep | RetargetChange::All => {
                        named.is_empty() || rule.creatures_only
                    }
                })
                .ok_or(EvaluationError::UnsupportedAction(kind))?;
            ProgramEffect::RetargetStackObject {
                target: super::object_value(registers, object.index)?.clone(),
                chooser: Some(super::player_value(registers, chooser.index)?),
                rule,
                named: named
                    .first()
                    .map(|register| super::object_value(registers, register.index).cloned())
                    .transpose()?,
            }
        }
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
        (ActionKind::AttachObjects, [attachments, target]) => {
            ProgramEffect::CoreAction(super::CoreActionEffect::AttachObjects {
                attachments: super::object_set_value(registers, attachments.index)?.to_vec(),
                target: target_value(registers, target.index)?.clone(),
            })
        }
        (ActionKind::UnattachObjects, [attachments]) => {
            ProgramEffect::CoreAction(super::CoreActionEffect::UnattachObjects {
                attachments: super::object_set_value(registers, attachments.index)?.to_vec(),
            })
        }
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    });
    Ok(())
}
