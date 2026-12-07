//! Instant timing conditioned on the cast's original sorcery window (CR 601.2).
use super::{EngineFault, MagicEngine};
use crate::state::{MagicEventKind, ObjectReference, ObjectRole};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn capture(
    engine: &MagicEngine,
    face: vizier_content_magic::FaceDefId,
    caster: PlayerId,
) -> crate::state::CastTiming {
    if !engine.sorcery_timing(caster) && ability(engine, face).is_some() {
        crate::state::CastTiming::OutsideSorcery
    } else {
        crate::state::CastTiming::Sorcery
    }
}

fn ability(
    engine: &MagicEngine,
    face: vizier_content_magic::FaceDefId,
) -> Option<&vizier_content_magic::AbilityDefinition> {
    engine
        .pack
        .abilities_of_face(face)
        .into_iter()
        .find(|a| engine.pack.has_cleanup_flash(a))
}

pub(super) fn append_entry(
    engine: &MagicEngine,
    spell: ObjectId,
    permanent: ObjectId,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(ObjectRole::Spell(state)) = engine.state.objects().get(spell).map(|o| &o.role) else {
        return Ok(());
    };
    if !state.choices.cast_outside_sorcery_timing.is_outside()
        || state.cast_via == crate::state::CastMethod::Copy
    {
        return Ok(());
    }
    let face = engine
        .state
        .objects()
        .get(spell)
        .and_then(|o| o.representation.card_like())
        .map(|card| card.face.face)
        .ok_or(EngineFault::SpellDefinition)?;
    let producer = ability(engine, face).ok_or(EngineFault::AbilityDefinition)?;
    let payload = engine
        .pack
        .catalog()
        .linked_ability_pair(producer.id)
        .ok_or(EngineFault::AbilityDefinition)?;
    let program = engine
        .pack
        .catalog()
        .ability(payload)
        .and_then(|a| a.programs.resolution)
        .ok_or(EngineFault::AbilityDefinition)?;
    let id = engine
        .state
        .effects()
        .next_id_after_events(mutations.iter(), super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::EffectIdentity)?;
    mutations.push(super::schedule::program_event(
        engine.rules_query(),
        id,
        super::schedule::ScheduledProgramContext {
            source: ObjectReference::Live(permanent),
            controller: state.controller,
            provenance_program: program,
        },
        producer.id,
        vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::Cleanup),
        &[],
    )?);
    Ok(())
}
