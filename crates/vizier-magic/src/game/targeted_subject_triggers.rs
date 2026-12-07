//! Targeting observations whose subject differs from the observing permanent.
use super::{
    CommittedEvent, EngineFault, ObjectId, ObjectReference, ObservedTrigger, RulesQuery, TypedValue,
};
use crate::state::{ObjectRole, TargetRef, ZoneKind};
use std::collections::BTreeSet;
use vizier_content_magic::{
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

pub(super) fn collect(
    query: RulesQuery<'_>,
    targets: &BTreeSet<ObjectId>,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    for &source in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
        if !query.object(source).is_some_and(
            |object| matches!(&object.role, ObjectRole::Permanent(status) if !status.phased_out),
        ) {
            continue;
        }
        let current = query
            .current_characteristics(source)
            .map_err(|_| EngineFault::Characteristics)?;
        let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        for ability in current
            .abilities
            .iter()
            .filter_map(|id| query.pack.catalog().ability(*id))
        {
            let Some(trigger) = &ability.trigger else {
                continue;
            };
            if trigger.event != TriggerEventKind::BecomesTarget
                || trigger.subject != TriggerSubject::Any
            {
                continue;
            }
            if trigger.source_tap_condition != SourceTapCondition::Any
                || trigger.controller_scope != TriggerControllerScope::Any
                || trigger.condition_program.is_some()
            {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            }
            for &target in targets {
                if trigger.exclude_source && source == target {
                    continue;
                }
                if !query.object(target).is_some_and(|object| matches!(&object.role, ObjectRole::Permanent(status) if !status.phased_out)) {continue;}
                if trigger
                    .object_filter
                    .as_ref()
                    .is_some_and(|filter| !match filter {
                        vizier_content_magic::TargetPredicate::PermanentCharacteristics {
                            ..
                        } => crate::game::query::permanent_characteristics_match(
                            query,
                            target,
                            filter,
                            Some(controller),
                            Some(&ObjectReference::Live(source)),
                        ),
                        _ => crate::game::query::predicate_matches(
                            query,
                            filter,
                            controller,
                            None,
                            &TargetRef::Object(target),
                        ),
                    })
                {
                    continue;
                }
                output.push(ObservedTrigger {
                    address: query.address(),
                    ability: ability.clone(),
                    source: ObjectReference::Live(source),
                    controller,
                    caused_by: event.sequence,
                    captured: vec![TypedValue::Object(ObjectReference::Live(target))],
                });
            }
        }
    }
    Ok(())
}
