//! Earthbend composes the canonical layers, counters, and delayed-trigger owners.
use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::{EngineFault, MagicEngine};
use crate::state::{MagicEventKind, TargetRef};
use vizier_content_magic::AbilityDefId;

pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
    target: &TargetRef,
    amount: u16,
    return_definition: (AbilityDefId, u32),
) -> Result<(), EngineFault> {
    let TargetRef::Object(object) = target else {
        return Ok(());
    };
    if engine.state.objects().get(*object).is_none() {
        return Ok(());
    }
    super::land_animation::plan(engine, source, sink, *object, None)?;
    add_counters(engine, target, i64::from(amount), sink.mutations)?;
    let next_id =
        |sink: &mut CoreActionSink<'_>| sink.effect_ids.next().ok_or(EngineFault::EffectIdentity);
    let catalog = engine.pack.catalog();
    let parent = catalog
        .ability(return_definition.0)
        .ok_or(EngineFault::AbilityDefinition)?;
    let ability = catalog
        .ability_on_owner(parent.owner, return_definition.1)
        .ok_or(EngineFault::AbilityDefinition)?;
    let delayed_id = next_id(sink)?;
    sink.mutations
        .push(super::schedule::triggered_definition_event(
            engine,
            delayed_id,
            super::schedule::ScheduledProgramContext {
                source: source.source.clone(),
                controller: source.controller,
                provenance_program: source.program,
            },
            ability,
            target,
            vizier_rules::DurationKind::Permanent,
            &[],
        )?);
    Ok(())
}

/// Repeated instructions can target the same land. Read the last planned
/// counter change so both instructions are committed in their printed order.
pub(super) fn add_counters(
    engine: &MagicEngine,
    target: &TargetRef,
    amount: i64,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let mut change = Vec::new();
    super::source_counter::change_target(
        engine,
        target,
        vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
        amount,
        &mut change,
    )?;
    for event in &mut change {
        if let MagicEventKind::ObjectCounterChanged {
            object,
            kind,
            before,
            after,
            ..
        } = event
            && let Some(planned) = mutations.iter().rev().find_map(|event| match event {
                MagicEventKind::ObjectCounterChanged {
                    object: previous,
                    kind: counter,
                    after,
                    ..
                } if previous == object && counter == kind => Some(*after),
                _ => None,
            })
        {
            *before = planned;
            *after = (planned.get() + amount).into();
        }
    }
    mutations.extend(change);
    Ok(())
}

#[cfg(test)]
#[path = "earthbend_tests.rs"]
pub(super) mod tests;
