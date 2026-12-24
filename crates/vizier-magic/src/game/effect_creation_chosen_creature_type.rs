//! Materialize the chosen type through the canonical card-type effect owner.
use super::{
    ContinuousEffectContext, EffectId, EngineFault, MagicEventKind, ObjectId, ProgramCapture,
    ProgramCaptureValue, RulesQuery,
};

pub(super) fn mutation(
    engine: RulesQuery<'_>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    captures: &[ProgramCapture],
    target: Option<ObjectId>,
    subtype_capture: u16,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let subtype = captures
        .iter()
        .find_map(|capture| {
            if capture.tag != subtype_capture {
                return None;
            }
            match capture.value {
                ProgramCaptureValue::CreatureType(id) => Some(id),
                ProgramCaptureValue::Ability(_)
                | ProgramCaptureValue::Color(_)
                | ProgramCaptureValue::BasicLandType(_)
                | ProgramCaptureValue::Int(_)
                | ProgramCaptureValue::ObjectSet(_)
                | ProgramCaptureValue::Object(_)
                | ProgramCaptureValue::Target(_) => None,
            }
        })
        .filter(|id| engine.pack.creature_types.contains(id))
        .ok_or(EngineFault::Characteristics)?;
    let name = &engine
        .pack
        .catalog()
        .registries
        .subtypes
        .get(subtype)
        .ok_or(EngineFault::Characteristics)?
        .external_id;
    super::change_card_types_mutation(
        engine,
        effect_id,
        context,
        target.ok_or(EngineFault::Characteristics)?,
        [],
        Some(name),
        vizier_content_magic::CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
    )
}
