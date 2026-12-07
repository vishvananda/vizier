//! Mana followups use the same untap restriction owner as resolving spells.
use super::{EngineFault, MagicEngine, ManaAbilityActivation};
use crate::state::{MagicEventKind, ObjectReference, TargetRef};
use vizier_rules::DurationKind;

pub(super) fn append(
    engine: &MagicEngine,
    activation: ManaAbilityActivation,
    target: &TargetRef,
    duration: DurationKind,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let TargetRef::Object(target) = target else {
        return Err(EngineFault::ManaAbilityEffect);
    };
    if *target != activation.source {
        return Err(EngineFault::ManaAbilityEffect);
    }
    let controller = engine
        .controller(activation.source)
        .ok_or(EngineFault::ManaAbilityPlayer)?;
    let program = engine
        .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
        .and_then(|ability| ability.programs.resolution)
        .ok_or(EngineFault::ManaAbilityProgram)?;
    let id = engine
        .state
        .effects()
        .next_id_after_events(mutations.iter(), super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::EffectIdentity)?;
    mutations.push(super::untap_step_restriction::effect_event(
        engine.rules_query(),
        id,
        &ObjectReference::Live(activation.source),
        controller,
        program,
        *target,
        super::untap_step_restriction::UntapDeadline::for_effect_controller(duration),
    ));
    Ok(())
}

#[cfg(test)]
#[path = "mana_next_untap_tests.rs"]
pub(super) mod tests;
