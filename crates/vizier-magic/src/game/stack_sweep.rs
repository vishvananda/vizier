//! "Counter all spells", "exile all spells": each object of a set leaves the
//! stack as the instruction happens (rules 405.5, 608.2c and 701.6a).
//!
//! An object that cannot be countered stays. A countered ability ceases to
//! exist (rule 113.7a), and an exiled ability does too. The resolving object
//! leaves through its own exit. Work is linear in the set.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::ObjectId;

use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::query::RulesQuery;
use super::{EngineFault, MagicEngine};
use crate::state::{ObjectReference, ObjectRole, TargetRef};

/// Whether countering this object of the stack moves it.
pub(super) fn counterable(
    query: RulesQuery<'_>,
    object: ObjectId,
    countering_spell: Option<ObjectId>,
) -> Result<bool, EngineFault> {
    let inherent = query
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::InherentAbility(_)));
    Ok(inherent
        || super::zone_move::counter_request_by(
            query,
            &TargetRef::Object(object),
            countering_spell,
        )?
        .is_some())
}

pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    counter: bool,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    let stack = engine.location(crate::state::ZoneKind::Stack, None);
    for reference in objects {
        if source.stack_object == *reference {
            continue;
        }
        let ObjectReference::Live(object) = *reference else {
            continue;
        };
        let Some(value) = query.object(object) else {
            continue;
        };
        if value.location != stack {
            continue;
        }
        // An ability that the game itself made is an ability as any other.
        if matches!(value.role, ObjectRole::InherentAbility(_)) {
            sink.requests
                .push(crate::state::ZoneChangeRequest::retire(object));
        } else if counter {
            super::core_action_plan::plan_counter_stack(
                query,
                source,
                &TargetRef::Object(object),
                None,
                sink,
            )?;
        } else {
            sink.requests
                .push(super::turn_end::leave_for_exile(query, object)?);
        }
    }
    Ok(())
}
