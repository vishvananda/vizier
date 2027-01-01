//! Snapshot the actual production before any mana is spent (rules 106 and 605.3b).

use crate::game::effect_creation::{
    ContinuousEffectContext, ContinuousEffectRequest, push_continuous_effect,
};
use crate::game::evaluator::{ProgramCaptureValue, ProgramEffect};
use crate::game::{EngineFault, MagicEngine, ManaAbilityActivation};
use crate::state::{MagicEventKind, ManaKind, ManaUnit, ObjectReference};
use vizier_content_magic::AbilityDefinition;
use vizier_core::PlayerId;

/// The shared priority and payment commit path. Planning and querying a
/// source never installs an effect.
pub(super) fn append(
    engine: &MagicEngine,
    activation: ManaAbilityActivation,
    definition: &AbilityDefinition,
    controller: PlayerId,
    effect: ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let ProgramEffect::CreateContinuousEffect {
        ability,
        resolution,
        duration,
        mut captures,
    } = effect
    else {
        return Err(EngineFault::ManaAbilityShape);
    };
    if ability != definition.id {
        return Err(EngineFault::ManaAbilityShape);
    }
    let catalog = engine.pack.catalog();
    let [contribution] = definition.programs.continuous.as_slice() else {
        return Err(EngineFault::ManaAbilityShape);
    };
    let program = definition
        .programs
        .resolution
        .ok_or(EngineFault::ManaAbilityProgram)?;
    let color = vizier_content_magic::mana_color_capture(
        catalog
            .program(program)
            .ok_or(EngineFault::ManaAbilityProgram)?,
        catalog
            .program(*contribution)
            .ok_or(EngineFault::ManaAbilityProgram)?,
    )
    .ok_or(EngineFault::ManaAbilityShape)?;
    // Read the same memoized production as the payment, after replacement
    // but before separate triggered mana (106.12). The final mana pool
    // could already have spent the entire production.
    let source = ObjectReference::Live(activation.source);
    let production = engine.mana_production(activation)?;
    let Some(kind) = produced_color(production.units(), &source)? else {
        return Ok(());
    };
    let capture = captures
        .iter_mut()
        .find(|capture| capture.tag == color)
        .ok_or(EngineFault::ManaAbilityShape)?;
    capture.value = ProgramCaptureValue::Int(super::super::mana_kind_tag(kind));
    let id = engine
        .state
        .effects()
        .next_id_after_events(mutations.iter(), crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::EffectIdentity)?;
    push_continuous_effect(
        engine.rules_query(),
        &mut vec![id].into_iter(),
        ContinuousEffectContext {
            source_object: &source,
            color_words: None,
            duration_source: &source,
            controller,
            provenance_program: program,
        },
        &ContinuousEffectRequest {
            ability,
            resolution,
            duration,
            captures: &captures,
        },
        mutations,
    )
}

/// Only mana of this production supplies a color. Distinct colors from
/// the same source would require a choice this instruction does not have.
pub(super) fn produced_color(
    units: &[ManaUnit],
    source: &ObjectReference,
) -> Result<Option<ManaKind>, EngineFault> {
    let mut result = None;
    for unit in units {
        if &unit.source != source || unit.amount.get() <= 0 || unit.kind == ManaKind::Colorless {
            continue;
        }
        if result.is_some_and(|previous| previous != unit.kind) {
            return Err(EngineFault::ManaAbilityShape);
        }
        result = Some(unit.kind);
    }
    Ok(result)
}
