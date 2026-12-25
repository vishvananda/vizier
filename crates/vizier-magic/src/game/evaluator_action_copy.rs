//! Typed copy action evaluation.
use super::super::token_definition_value;
use super::{
    ActionKind, ColorSet, EvaluationError, ProgramEffect, Register, RegisterFile, bool_value,
    copy_base_stats, int_value, object_value, player_value, spell_copies, target_value,
};
pub(super) const fn is_copy_action(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::Copy
            | ActionKind::Embalm
            | ActionKind::InstantiateCopy
            | ActionKind::CasualtyLoyaltyCopy
            | ActionKind::CopyStackObject
            | ActionKind::CopyTargetSpell
            | ActionKind::CopyStackObjectForEach
            | ActionKind::CopyResolvingSpell
            | ActionKind::DemonstrateCopy
            | ActionKind::MayBecomeCopyOfTarget
    )
}

pub(super) fn evaluate_copy(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if kind == ActionKind::Embalm {
        return super::embalm::evaluate(inputs, registers, effects);
    }
    if matches!(kind, ActionKind::Copy | ActionKind::InstantiateCopy) {
        return copy_base_stats::evaluate(kind, inputs, registers, effects);
    }
    if matches!(
        kind,
        ActionKind::CopyStackObject | ActionKind::CasualtyLoyaltyCopy
    ) {
        return spell_copies::evaluate(kind, inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::CopyStackObjectForEach {
        return spell_copies::evaluate_for_each(inputs, registers, effects);
    }
    match (kind, inputs) {
        (ActionKind::DemonstrateCopy, [source]) => {
            effects.push(ProgramEffect::DemonstrateCopy {
                source: object_value(registers, source.index)?.clone(),
            });
        }
        (ActionKind::CopyResolvingSpell, [copier]) => {
            effects.push(ProgramEffect::CopyResolvingSpell {
                copier: player_value(registers, copier.index)?,
            });
        }
        (
            ActionKind::CopyTargetSpell,
            [
                target,
                replace_colors,
                colors,
                may_choose_new_targets,
                options @ ..,
            ],
        ) if options.len() <= 2 => {
            let controller = options
                .first()
                .map(|register| player_value(registers, register.index))
                .transpose()?;
            let exceptions = options
                .get(1)
                .map(|register| token_definition_value(registers, register.index))
                .transpose()?;
            let color_mask = int_value(registers, colors.index)?;
            let colors = u8::try_from(color_mask)
                .ok()
                .and_then(|bits| ColorSet::from_bits(bits).ok())
                .ok_or(EvaluationError::InvalidColorMask(color_mask))?;
            effects.push(ProgramEffect::CopyTargetSpell {
                target: target_value(registers, target.index)?.clone(),
                replace_colors: bool_value(registers, replace_colors.index)?,
                colors,
                may_choose_new_targets: bool_value(registers, may_choose_new_targets.index)?,
                controller,
                exceptions,
            });
        }
        (ActionKind::MayBecomeCopyOfTarget, [target, copy_colors, retain_source_ability]) => {
            effects.push(ProgramEffect::BecomeCopyOfTarget {
                target: target_value(registers, target.index)?.clone(),
                copy_colors: bool_value(registers, copy_colors.index)?,
                retain_source_ability: bool_value(registers, retain_source_ability.index)?,
            });
        }
        (kind, _) => return Err(EvaluationError::UnsupportedAction(kind)),
    }
    Ok(())
}
