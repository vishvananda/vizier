//! The cards of a set that would satisfy a predicate as permanents, read
//! before they enter (rule 614.12).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::PlayerId;
use vizier_rules::ObjectPredicate;

use super::evaluator::PredicateInput;
use super::query::RulesQuery;
use crate::state::{
    ObjectReference, ObjectRole, TargetRef, TextWordSubstitution, ZoneChangeContext, ZoneKind,
};

/// The predicate reads each card on one preview of the whole batch, so the
/// continuous effects of the battlefield apply to it. Each card enters under
/// `controller`, or under its owner's control without one. A card that cannot enter
/// is not a member. One preview and one test for each card.
pub(in crate::game) fn matching(
    query: &RulesQuery<'_>,
    objects: &[ObjectReference],
    controller: Option<PlayerId>,
    predicate: &ObjectPredicate,
    inputs: &[PredicateInput<'_>],
    substitutions: &[TextWordSubstitution],
) -> Option<Vec<ObjectReference>> {
    let battlefield = query.optional_location(ZoneKind::Battlefield, None)?;
    let mut requests = Vec::with_capacity(objects.len());
    let mut members = Vec::with_capacity(objects.len());
    for reference in objects {
        let ObjectReference::Live(object) = reference else {
            continue;
        };
        if query
            .object(*object)
            .is_none_or(|state| state.location == battlefield)
        {
            continue;
        }
        let controller = match controller {
            Some(player) => player,
            None => query.owner(*object)?,
        };
        if let Some(request) =
            super::zone_move::plan(*query, &TargetRef::Object(*object), battlefield, controller)
                .ok()?
        {
            requests.push(request);
            members.push(*object);
        }
    }
    if requests.is_empty() {
        return Some(Vec::new());
    }
    let batch = crate::state::propose_zone_changes(
        query.magic_state(),
        &ZoneChangeContext {
            catalog: query.pack.catalog(),
            characteristic_rules: query.characteristic_rules,
        },
        &requests,
    )
    .ok()?;
    let mut preview = query.magic_state().clone();
    crate::state::apply_zone_change_batch_in_event(&mut preview, &batch).ok()?;
    let held = super::query_environment::RulesEnvironment::new(
        query.pack,
        query.characteristic_rules,
        query.cost_regions,
    )
    .for_flow(&preview, query.address())
    .ok()?;
    let mut matched = Vec::new();
    for member in members {
        let Some(arrival) = batch
            .transitions
            .iter()
            .find(|transition| transition.old_object == member)
            .and_then(|transition| {
                transition
                    .successors
                    .iter()
                    .find(|successor| matches!(successor.object.role, ObjectRole::Permanent(_)))
            })
        else {
            continue;
        };
        if super::evaluator::predicate_holds(
            &held,
            &ObjectReference::Live(arrival.object.id),
            predicate,
            inputs,
            substitutions,
        )
        .ok()?
        {
            matched.push(ObjectReference::Live(member));
        }
    }
    Some(matched)
}
