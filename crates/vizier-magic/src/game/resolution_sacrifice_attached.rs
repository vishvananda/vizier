//! Candidate matching for a sacrifice that excludes an Aura's attached object.

use crate::state::{StackAbilityState, TargetRef, TypedValue};
use vizier_content_magic::TargetPredicate;
use vizier_core::ObjectId;

use super::query::RulesQuery;

pub(super) fn candidate_matches(
    query: RulesQuery<'_>,
    ability: &StackAbilityState,
    predicate: &TargetPredicate,
    candidate: ObjectId,
) -> bool {
    let TargetPredicate::PermanentTypesOtherThanAttachedObject(card_types) = predicate else {
        return super::query::predicate_matches(
            query,
            predicate,
            ability.controller,
            None,
            &TargetRef::Object(candidate),
        );
    };

    super::query::permanent_types_other_than_attached(
        query,
        card_types,
        attached_object(query, ability),
        candidate,
    )
}

fn attached_object(query: RulesQuery<'_>, ability: &StackAbilityState) -> Option<ObjectId> {
    let trigger = query
        .pack
        .catalog()
        .ability(ability.definition)?
        .trigger
        .as_ref()?;
    if trigger.subject == vizier_content_magic::TriggerSubject::AttachedObject {
        ability.captured.last().and_then(|value| match value {
            TypedValue::Object(reference) => {
                query.reference_object(reference).map(|object| object.id)
            }
            TypedValue::Bool(_)
            | TypedValue::Integer(_)
            | TypedValue::Player(_)
            | TypedValue::Component(_)
            | TypedValue::AbilityDefinition(_)
            | TypedValue::BasicLandType(_)
            | TypedValue::CardDefinition(_)
            | TypedValue::CardName(_)
            | TypedValue::CreatureType(_)
            | TypedValue::CardType(_)
            | TypedValue::Color(_)
            | TypedValue::KeywordAbility(_)
            | TypedValue::Rule(_) => None,
        })
    } else {
        super::query::attached_object_for_reference(query, &ability.source)
    }
}
