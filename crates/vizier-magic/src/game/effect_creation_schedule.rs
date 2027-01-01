use super::super::query::RulesQuery;
use super::super::{EngineFault, evaluator::ProgramEffect};
use crate::state::{EffectId, MagicEventKind, StackAbilityState};

pub(super) fn push(
    engine: RulesQuery<'_>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    effect: &ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<bool, EngineFault> {
    let context = |controller| super::super::schedule::ScheduledProgramContext {
        source: ability.source.clone(),
        controller,
        provenance_program: ability.program,
    };
    let event = match effect {
        ProgramEffect::ScheduleProgram {
            ability: definition,
            second,
            boundary,
            captures,
        } => {
            let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            super::super::schedule::program_event(
                engine,
                effect_id,
                context(ability.controller),
                super::super::schedule::Payload {
                    creator: *definition,
                    second: *second,
                },
                *boundary,
                captures,
            )?
        }
        ProgramEffect::ProgramForObjectControllerSchedule {
            ability: definition,
            boundary,
            object,
            captures,
        } => {
            let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            super::super::schedule::program_for_object_controller_event(
                engine,
                effect_id,
                context(ability.controller),
                *definition,
                *boundary,
                object,
                captures,
            )?
        }
        ProgramEffect::ScheduleCancellableProgram {
            ability: definition,
            boundary,
            payer,
            cost,
            captures,
        } => {
            let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            super::super::schedule::cancellable_program_event(
                engine,
                effect_id,
                context(ability.controller),
                *definition,
                *boundary,
                super::super::schedule::ScheduleCancellation {
                    payer: *payer,
                    cost: *cost,
                },
                captures,
            )?
        }
        _ => return Ok(false),
    };
    mutations.push(event);
    Ok(true)
}
