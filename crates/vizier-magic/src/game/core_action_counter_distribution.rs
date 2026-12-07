//! Distribute an announced counter total among still-legal targets.

use super::core_action_plan::{CoreActionSink, CoreActionSource, announced_shares};
use super::evaluator::CoreActionEffect;
use super::{EngineFault, MagicEngine};
use crate::state::ObjectReference;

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
    let Some(spell) = engine.rules_query().stack_spell(stack_object) else {
        return Err(EngineFault::UnsupportedTriggerEffect);
    };
    for (target, amount) in announced_shares(spell, *target_group, *total, targets)? {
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
