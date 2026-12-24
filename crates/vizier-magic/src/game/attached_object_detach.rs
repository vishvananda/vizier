use vizier_core::ObjectId;

use super::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ObjectReference, RulesSource, StackAbilityState, ZoneChangeRequest};

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
) -> MagicOutcome {
    let mut before = vec![super::resolve::start_resolving(engine, stack_object)];
    if let Some(attached) =
        super::query::attached_object_for_reference(engine.rules_query(), &ability.source)
    {
        before.extend(super::reconfigure::detach_events(
            engine,
            &ObjectReference::Live(attached),
        ));
    }
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ability.source.clone()),
        super::command::BoundaryPlan {
            reveal_grants: Vec::new(),
            before,
            zone_change_batches: vec![vec![ZoneChangeRequest::retire(stack_object)]],
            after: vec![super::resolve::stop_resolving(engine, stack_object)],
            ..super::command::BoundaryPlan::default()
        },
        engine.priority_starter(),
    )
}
