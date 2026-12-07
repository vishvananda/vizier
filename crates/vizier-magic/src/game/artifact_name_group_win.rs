//! A Magic name-group condition evaluated against the resolved battlefield.
use super::core_action_plan::CoreActionSink;
use super::evaluator::CoreActionEffect;
use super::{EngineFault, MagicEngine};
use crate::state::{EndReason, ObjectRole, RuleTag, ZoneKind};
use vizier_content_magic::PermanentType;

pub(super) fn plan_action(
    engine: &MagicEngine,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let CoreActionEffect::WinIfArtifactNameGroupAtLeast { player, minimum } = action else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let query = engine.rules_query();
    if !query.participating_players().contains(player) {
        return Ok(());
    }
    let battlefield = query.objects_in(query.location(ZoneKind::Battlefield, None));
    let largest = vizier_engine::query_aggregate::largest_group(
        battlefield.iter().copied(),
        None,
        |object| {
            if !matches!(query.object(object).map(|object| &object.role),
                Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out)
                || query
                    .current_controller(object)
                    .map_err(|_| EngineFault::Characteristics)?
                    != Some(*player)
                || !query.object_has_permanent_type(object, PermanentType::Artifact)?
            {
                return Ok(None);
            }
            Ok(Some(
                query
                    .current_characteristics_shared(object)
                    .map_err(|_| EngineFault::Characteristics)?
                    .name,
            ))
        },
    )
    .map_err(|error| match error {
        vizier_engine::query_aggregate::Error::Query(fault) => fault,
        vizier_engine::query_aggregate::Error::Overflow
        | vizier_engine::query_aggregate::Error::CollectionBound => EngineFault::Characteristics,
    })?;
    if largest < i64::from(*minimum) {
        return Ok(());
    }
    let after = sink
        .after
        .as_deref_mut()
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    after.extend(super::state_based::directed_win(
        engine,
        *player,
        EndReason::Rule(RuleTag(120_005)),
    )?);
    Ok(())
}
