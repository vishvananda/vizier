//! Paid tap references remain public historical information after a spell is copied.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    MagicEngine,
    state::{ObjectRole, ObjectState, StackChoices},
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
    let Some(face) = object.representation.card_like().map(|card| card.face.face) else {
        return false;
    };
    let Some(count) = crate::game::conspire::face_tap_count(engine, face, choices) else {
        return false;
    };
    count > 0
        && spell.choices == *choices
        && usize::from(count) == choices.ordered_objects.len()
        && choices
            .ordered_objects
            .iter()
            .enumerate()
            .all(|(index, reference)| {
                !choices.ordered_objects[..index].contains(reference)
                    && super::public_cost_object(engine, reference)
            })
}
