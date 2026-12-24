//! Captured color protection is a public, target-bound rules grant.
use super::{ContinuousEffectContext, EngineFault, ProgramCapture, ProgramCaptureValue};
use crate::game::query::RulesQuery;
use crate::state::{
    CAPTURED_COLOR_PROTECTION, Duration, EffectId, EffectKind, EffectState, MagicEventKind,
    ObjectReference, RuleQueryEffect, RuleQueryKind, RulesSource, TypedValue,
};
use vizier_core::ObjectId;

pub(super) fn mutation(
    engine: RulesQuery<'_>,
    id: EffectId,
    context: ContinuousEffectContext<'_>,
    captures: &[ProgramCapture],
    target: Option<ObjectId>,
    colors_capture: u16,
) -> Result<MagicEventKind, EngineFault> {
    // Votes and recorded choices supply a bit mask. A scalar resolution
    // decision carries a Color, whose ordinal is not a mask.
    let value = captures
        .iter()
        .find(|capture| capture.tag == colors_capture)
        .ok_or(EngineFault::Characteristics)?;
    let colors = match value.value {
        ProgramCaptureValue::Color(color) => {
            i64::from(super::super::text_words::color_to_mana(color).runtime_bit())
        }
        ProgramCaptureValue::Int(mask) => mask,
        _ => return Err(EngineFault::Characteristics),
    };
    if !(1..=31).contains(&colors) {
        return Err(EngineFault::Characteristics);
    }
    Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(context.source_object.clone()),
        controller: Some(context.controller),
        created_at: engine.next_timestamp(),
        duration: Duration::Permanent,
        program: context.provenance_program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: CAPTURED_COLOR_PROTECTION,
            predicate: None,
            priority: 0,
        }),
        captured: vec![
            TypedValue::Object(ObjectReference::Live(
                target.ok_or(EngineFault::Characteristics)?,
            )),
            TypedValue::Integer(colors.into()),
        ],
    })))
}
