//! Public casualty selections are pinned to one paid additional sacrifice.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::MagicCost;
use crate::{
    MagicEngine,
    state::{ObjectReference, ObjectRole, ObjectState, StackChoices},
};
pub(super) fn public_selection(
    engine: &MagicEngine,
    object: &ObjectState,
    choices: &StackChoices,
) -> bool {
    let spell = match &object.role {
        ObjectRole::Spell(spell) => spell,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return false,
    };
    let [reference @ ObjectReference::LastKnown(_)] = choices.ordered_objects.as_slice() else {
        return false;
    };
    choices.casualty_paid.is_paid()
        && spell.choices == *choices
        && (spell.cost.has_single_additional_object_cost()
            || copied_payment(engine, object, choices))
        && object
            .representation
            .card_like()
            .and_then(|card| engine.pack.catalog().face(card.face.face))
            .is_some_and(|face| {
                engine.pack.abilities(face.card).iter().any(|ability| {
                    matches!(
                        ability
                            .trigger
                            .as_ref()
                            .and_then(|trigger| trigger.intervening_condition.as_ref()),
                        Some(vizier_content_magic::TriggerConditionDefinition::SourceCasualtyPaid(_) | vizier_content_magic::TriggerConditionDefinition::SourceCasualtyVariablePaid)
                    )
                })
            })
        && super::public_cost_object(engine, reference)
}

// A copy pays no costs. Its copied choices refer to the original public
// sacrifice; authenticate that witness against the exact retained source.
fn copied_payment(engine: &MagicEngine, object: &ObjectState, choices: &StackChoices) -> bool {
    let spell = match &object.role {
        ObjectRole::Spell(spell) => spell,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return false,
    };
    if spell.cast_via != crate::state::CastMethod::Copy {
        return false;
    }
    let Some(copy) = object
        .representation
        .card_like()
        .and_then(|card| card.copy.as_ref())
    else {
        return false;
    };
    let query = engine.rules_query();
    let mut copied_from = copy.copied_from.clone();
    if query
        .resume_information_reference(&mut copied_from)
        .is_none()
    {
        return false;
    }
    let Some(source) = query.reference_object(&copied_from) else {
        return false;
    };
    match &source.role {
        ObjectRole::Spell(original) => {
            original.choices.casualty_paid.is_paid()
                && original.choices.ordered_objects == choices.ordered_objects
        }
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => false,
    }
}
