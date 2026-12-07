use super::{ContinuousEffectContext, EngineFault, MagicEventKind, RulesQuery, captured_color};
use crate::state::{EffectId, EffectKind, TypedValue};

pub(super) fn mutation(
    engine: RulesQuery<'_>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    mutation: &super::ContinuousEffectMutation<'_>,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let captures = mutation.captures;
    let target = mutation.target.ok_or(EngineFault::Characteristics)?;
    let color_captures = match *mutation.operation {
        vizier_content_magic::StaticOperation::SetCapturedColors { color_captures, .. } => {
            color_captures
        }
        vizier_content_magic::StaticOperation::SetCapturedColor { color_capture, .. }
        | vizier_content_magic::StaticOperation::SetSourceChosenColor { color_capture, .. } => {
            return Ok(Some(engine.color_effect(
                effect_id,
                context,
                target,
                captured_color(captures, color_capture)?,
            )));
        }
        _ => return Err(EngineFault::Characteristics),
    };
    let colors = color_captures
        .into_iter()
        .map(|tag| captured_color(captures, tag))
        .collect::<Result<Vec<_>, _>>()?;
    let mut event = engine.color_effect(effect_id, context, target, colors[0]);
    if let MagicEventKind::EffectCreated(effect) = &mut event {
        let EffectKind::Continuous(continuous) = &mut effect.kind else {
            unreachable!()
        };
        continuous.parts[0].operation = super::super::command::SET_COLORS_EFFECT;
        continuous.parts[0].capture_range = 0..6;
        effect.captured.truncate(1);
        effect
            .captured
            .extend(colors.into_iter().map(TypedValue::Color));
    }
    Ok(Some(event))
}
