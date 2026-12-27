//! Materialize the chosen type through the canonical card-type effect owner.
use super::{
    ContinuousEffectContext, EffectId, EngineFault, MagicEventKind, ObjectId, ProgramCapture,
    ProgramCaptureValue, RulesQuery,
};

/// "In addition to its other types": the recipient takes the chosen creature
/// type or basic land type and loses nothing (rule 205.1b).
pub(super) fn added(
    engine: RulesQuery<'_>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    captures: &[ProgramCapture],
    target: Option<ObjectId>,
    subtype_capture: u16,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let value = captures
        .iter()
        .find(|capture| capture.tag == subtype_capture)
        .ok_or(EngineFault::Characteristics)?;
    let ProgramCaptureValue::BasicLandType(land_type) = value.value else {
        return change(
            engine,
            effect_id,
            context,
            captures,
            target,
            subtype_capture,
            vizier_content_magic::CardTypeChangeMode::RetainExisting,
        );
    };
    super::change_card_types_mutation(
        engine,
        effect_id,
        context,
        target.ok_or(EngineFault::Characteristics)?,
        [],
        Some(land_name(land_type)),
        vizier_content_magic::CardTypeChangeMode::RetainExisting,
    )
}

const fn land_name(land_type: vizier_content_magic::BasicLandType) -> &'static str {
    use vizier_content_magic::BasicLandType as Land;
    match land_type {
        Land::Plains => "Plains",
        Land::Island => "Island",
        Land::Swamp => "Swamp",
        Land::Mountain => "Mountain",
        Land::Forest => "Forest",
    }
}

pub(super) fn mutation(
    engine: RulesQuery<'_>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    captures: &[ProgramCapture],
    target: Option<ObjectId>,
    subtype_capture: u16,
) -> Result<Option<MagicEventKind>, EngineFault> {
    change(
        engine,
        effect_id,
        context,
        captures,
        target,
        subtype_capture,
        vizier_content_magic::CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
    )
}

fn change(
    engine: RulesQuery<'_>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    captures: &[ProgramCapture],
    target: Option<ObjectId>,
    subtype_capture: u16,
    mode: vizier_content_magic::CardTypeChangeMode,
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
                | ProgramCaptureValue::CardName(_)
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
        mode,
    )
}
