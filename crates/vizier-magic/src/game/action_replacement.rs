//! Keyword actions that a body replaces (rules 614.1a, 614.5 and 616.1), such
//! as "If a creature you control would explore, instead you scry 1, then that
//! creature explores".
//!
//! The step that would perform the action queues the body of one rule in its
//! place. The body performs the action again where the rule says so, and that
//! action asks the other rules. A rule changes an event and what comes of it
//! once, so the record names the rules that already did (rule 614.5).
//!
//! Where rules differ, one that only repeats the action is applied first. The
//! other rules then apply to each repetition, which gives the player no less
//! than any other order, so no order is asked.
//!
//! Work: linear in the permanents, and nothing in a game without event bodies.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefinition, ReplacedAction, StaticRestriction};
use vizier_core::{ObjectId, PlayerId};

use super::query::RulesQuery;
use super::resolution_evaluation::{Step, resolution_prefix, stage_prepared};
use super::{EngineFault, MagicEngine, event_body};
use crate::state::{CauseRef, MagicEventKind, ObjectReference, TargetRef, TypedValue};

/// The step that queues the body in place of `action` of the creature that
/// the player controls. `None` leaves the action as it is. A creature that has
/// left the battlefield is read as it last was there.
pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    action: ReplacedAction,
    (subject, player): (ObjectId, PlayerId),
) -> Result<Option<Step>, EngineFault> {
    let query = view.rules_query();
    let Some(record) = record(query, action, subject, player)? else {
        return Ok(None);
    };
    let mut plan = resolution_prefix(view, object);
    plan.after.extend(record);
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    Ok(Some(Step {
        state,
        initial,
        events,
        decision: None,
        pending: None,
        complete: false,
        work_required: None,
    }))
}

/// The mutations that queue the body of the rule that applies.
fn record(
    query: RulesQuery<'_>,
    action: ReplacedAction,
    subject: ObjectId,
    player: PlayerId,
) -> Result<Option<Vec<MagicEventKind>>, EngineFault> {
    if !query.pack.has_event_bodies() {
        return Ok(None);
    }
    let mut subject = ObjectReference::Live(subject);
    query
        .resume_information_reference(&mut subject)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    if !is_creature(query, &subject) {
        return Ok(None);
    }
    let applied = event_body::applied_rules(query);
    for alone in [true, false] {
        let expected = StaticRestriction::ReplaceActionWithBody { action, alone };
        let Some(rule) = event_body::rules(query, player, &expected)?
            .into_iter()
            .find(|rule| rule.source_id().is_some_and(|id| !applied.contains(&id)))
        else {
            continue;
        };
        let values = [TypedValue::Object(subject)]
            .into_iter()
            .chain(
                rule.source_id()
                    .into_iter()
                    .chain(applied.iter().copied())
                    .map(|id| TypedValue::Object(ObjectReference::Live(id))),
            )
            .collect::<Vec<_>>();
        let mut mutations = Vec::new();
        event_body::record(query, &mut mutations, vec![rule], &values)?;
        return Ok(Some(mutations));
    }
    Ok(None)
}

/// The creature of a replaced action, which the body names as a target. One
/// that left the battlefield keeps its number.
pub(super) fn replaced_actor(
    query: RulesQuery<'_>,
    definition: &AbilityDefinition,
    captured: &[TypedValue],
) -> Option<TargetRef> {
    definition.programs.event_body?;
    query
        .pack
        .ability_static_restrictions(definition)
        .find(|(_, rule)| matches!(rule, StaticRestriction::ReplaceActionWithBody { .. }))?;
    let Some(TypedValue::Object(subject)) = captured.first() else {
        return None;
    };
    let object = match subject {
        ObjectReference::Live(object) => *object,
        ObjectReference::LastKnown(known) => query.last_known(*known)?.object.id,
    };
    Some(TargetRef::Object(object))
}

fn is_creature(query: RulesQuery<'_>, subject: &ObjectReference) -> bool {
    let Some(creature) = query
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
    else {
        return false;
    };
    match subject {
        ObjectReference::Live(object) => query
            .current_characteristics_shared(*object)
            .is_ok_and(|current| current.type_line.card_types.contains(&creature)),
        ObjectReference::LastKnown(known) => query.last_known(*known).is_some_and(|value| {
            value
                .characteristics
                .type_line
                .card_types
                .contains(&creature)
        }),
    }
}
