//! The members of one grouped event, stored on the trigger. One trigger stands
//! for the whole event (rule 603.2c), and "those creatures", "them" and "that
//! many" read this list as it was observed (rules 608.2h and 603.10).
//!
//! Work: one pass over the members, with one ordered lookup for each.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_content_magic::{AbilityDefinition, TargetPredicate, TriggerObservationCondition};

use super::EngineFault;
use super::query::{RulesQuery, TargetingContext, target_matches_with_context};
use crate::state::{ObjectReference, ObjectRole, TargetRef, TypedValue};

/// Whether the ability stores the members of its event.
pub(super) fn keeps(ability: &AbilityDefinition) -> bool {
    ability
        .trigger
        .as_ref()
        .is_some_and(|trigger| vizier_content_magic::event_members::keeps(trigger))
}

/// Whether the ability reads how many objects its grouped event moved.
pub(super) fn counts(engine: RulesQuery<'_>, ability: &AbilityDefinition) -> bool {
    vizier_content_magic::event_members::counts_members(ability)
        && ability
            .programs
            .resolution
            .and_then(|id| engine.pack.catalog().program(id))
            .is_some_and(|program| {
                vizier_content_magic::event_parameter(
                    program,
                    vizier_content_magic::EventRole::Amount,
                )
                .is_some()
            })
}

/// The captures of a trigger that keeps these members. Each member appears
/// once. More members than the bound of a captured set is a fault.
pub(super) fn capture(
    members: impl IntoIterator<Item = ObjectReference>,
) -> Result<Vec<TypedValue>, EngineFault> {
    let mut seen = BTreeSet::new();
    let mut captured = Vec::new();
    for member in members {
        if !seen.insert(member.clone()) {
            continue;
        }
        if captured.len() == usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return Err(EngineFault::ProgramEvaluation);
        }
        captured.push(TypedValue::Object(member));
    }
    Ok(captured)
}

/// The members of "a spell that targets one or more permanents": each
/// permanent of the named types among the targets as they were chosen (rule
/// 601.2c). A permanent that leaves later keeps its record (rule 608.2h).
pub(super) fn targeted(
    query: RulesQuery<'_>,
    ability: &AbilityDefinition,
    spell: &ObjectReference,
) -> Result<Vec<TypedValue>, EngineFault> {
    let Some(TriggerObservationCondition::SpellTargetsPermanentTypes(types)) = ability
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.observation_condition.as_ref())
    else {
        return Err(EngineFault::ZoneTriggerMissingMetadata);
    };
    let Some(ObjectRole::Spell(cast)) = query.reference_object(spell).map(|object| &object.role)
    else {
        return Err(EngineFault::ZoneTriggerMissingMetadata);
    };
    let predicate = TargetPredicate::PermanentTypes(types.clone());
    capture(cast.choices.targets().filter_map(|target| {
        let TargetRef::Object(object) = target else {
            return None;
        };
        target_matches_with_context(
            query,
            &predicate,
            cast.controller,
            spell,
            None,
            target,
            TargetingContext::default(),
        )
        .then_some(ObjectReference::Live(*object))
    }))
}

/// Whether stored captures are a list of members. The list is empty when no
/// member has an object that a reader can name.
pub(super) fn schema(values: &[TypedValue]) -> bool {
    let mut seen = BTreeSet::new();
    values.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        && values.iter().all(|value| {
            let TypedValue::Object(member) = value else {
                return false;
            };
            seen.insert(member)
        })
}

/// The set input of the program. A member that left its zone is read as it
/// last existed there (rule 608.2h).
pub(super) fn input(
    engine: RulesQuery<'_>,
    captured: &[TypedValue],
) -> Option<Vec<ObjectReference>> {
    captured
        .iter()
        .map(|value| {
            let TypedValue::Object(member) = value else {
                return None;
            };
            let mut member = member.clone();
            engine.resume_information_reference(&mut member)?;
            Some(member)
        })
        .collect()
}
