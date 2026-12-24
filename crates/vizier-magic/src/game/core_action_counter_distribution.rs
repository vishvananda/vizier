//! Distribute an announced counter total among still-legal targets.

use super::core_action_plan::{CoreActionSink, CoreActionSource, announced_shares};
use super::evaluator::CoreActionEffect;
use super::{EngineFault, MagicEngine};
use crate::state::{ObjectReference, ObjectRole, StackChoices};

pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let CoreActionEffect::DistributeCounters {
        targets,
        counter_kind,
        total,
        target_group,
    } = action
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let ObjectReference::Live(stack_object) = source.stack_object else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    for (target, amount) in announced_shares(
        stack_choices(engine, stack_object)?,
        *target_group,
        *total,
        targets,
    )? {
        super::source_counter::change_target(
            engine,
            &target,
            *counter_kind,
            amount,
            sink.mutations,
        )?;
    }
    Ok(())
}

/// The choices of the spell or ability that divided the counters.
fn stack_choices(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
) -> Result<&StackChoices, EngineFault> {
    match &engine
        .state
        .active_object(object)
        .ok_or(EngineFault::StackObject)?
        .role
    {
        ObjectRole::Spell(spell) => Ok(&spell.choices),
        ObjectRole::StackAbility(ability) => Ok(&ability.choices),
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::Emblem { .. }
        | ObjectRole::InherentAbility(_) => Err(EngineFault::StackObject),
    }
}
