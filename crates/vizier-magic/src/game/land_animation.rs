//! Permanent land animation through Magic's canonical layers.
use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::{EngineFault, MagicEngine};
use crate::state::{Duration, MagicEventKind};
use vizier_content_magic::{CardTypeChangeMode, PermanentType};

pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
    object: vizier_core::ObjectId,
    subtype: Option<&str>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    let next_id =
        |sink: &mut CoreActionSink<'_>| sink.effect_ids.next().ok_or(EngineFault::EffectIdentity);
    let animation = super::effect_creation::change_card_types_mutation(
        engine,
        next_id(sink)?,
        super::effect_creation::ContinuousEffectContext {
            color_words: None,
            source_object: &source.source,
            duration_source: &source.source,
            controller: source.controller,
            provenance_program: source.program,
        },
        object,
        [Some(PermanentType::Creature), None, None, None],
        subtype,
        CardTypeChangeMode::RetainExisting,
    )?
    .ok_or(EngineFault::InvalidResolutionEffect)?;
    sink.mutations.push(animation);
    let base = query.base_power_toughness_effect(
        next_id(sink)?,
        &source.source,
        source.controller,
        source.program,
        object,
        (0, Some(0)),
    );
    sink.mutations.push(permanent_effect(base)?);
    let haste = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Haste")
        .ok_or(EngineFault::Characteristics)?;
    let grant = query.keyword_effect(
        next_id(sink)?,
        &source.source,
        source.controller,
        source.program,
        object,
        haste,
    );
    sink.mutations.push(permanent_effect(grant)?);
    Ok(())
}

fn permanent_effect(event: MagicEventKind) -> Result<MagicEventKind, EngineFault> {
    let MagicEventKind::EffectCreated(mut effect) = event else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    effect.duration = Duration::Permanent;
    Ok(MagicEventKind::EffectCreated(effect))
}
