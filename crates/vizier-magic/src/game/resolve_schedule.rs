use vizier_core::ObjectId;

use super::{EngineFault, MagicEngine, SpellResolutionPlan};
use crate::game::evaluator::ProgramEffect;
use crate::state::{ObjectReference, SpellState};

pub(super) fn plan(
    engine: &MagicEngine,
    spell_object: ObjectId,
    spell: &SpellState,
    effect: &ProgramEffect,
    plan: &mut SpellResolutionPlan,
) -> Result<bool, EngineFault> {
    let context = |controller| super::super::schedule::ScheduledProgramContext {
        source: ObjectReference::Live(spell_object),
        controller,
        provenance_program: spell.program,
    };
    let event = match effect {
        ProgramEffect::ScheduleProgram {
            ability,
            boundary,
            captures,
        } => {
            let id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            super::super::schedule::program_event(
                engine,
                id,
                context(spell.controller),
                *ability,
                *boundary,
                captures,
            )?
        }
        ProgramEffect::ProgramForObjectControllerSchedule {
            ability,
            boundary,
            object,
            captures,
        } => {
            let id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            super::super::schedule::program_for_object_controller_event(
                engine,
                id,
                context(spell.controller),
                *ability,
                *boundary,
                object,
                captures,
            )?
        }
        ProgramEffect::ScheduleCancellableProgram {
            ability,
            boundary,
            payer,
            cost,
            captures,
        } => {
            let id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            super::super::schedule::cancellable_program_event(
                engine,
                id,
                context(spell.controller),
                *ability,
                *boundary,
                super::super::schedule::ScheduleCancellation {
                    payer: *payer,
                    cost: *cost,
                },
                captures,
            )?
        }
        ProgramEffect::CreateDelayedTriggeredAbility {
            next_spell,
            ability,
            subject,
            duration,
            captures,
        } => {
            let id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            let create = if *next_spell {
                super::super::schedule::next_spell_program_event
            } else {
                super::super::schedule::triggered_program_event
            };
            create(
                engine,
                id,
                context(spell.controller),
                *ability,
                subject,
                duration.clone(),
                captures,
            )?
        }
        _ => return Ok(false),
    };
    plan.mutations.push(event);
    Ok(true)
}
