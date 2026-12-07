//! A committed teamwork tap group is public historical cost information.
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
    let ObjectRole::Spell(spell) = &object.role else {
        return false;
    };
    let catalog = engine.pack.catalog();
    choices.teamwork_paid.is_paid()
        && spell.choices == *choices
        && object
            .representation
            .card_like()
            .and_then(|card| catalog.face(card.face.face))
            .is_some_and(|face| {
                face.abilities
                    .iter()
                    .filter_map(|id| catalog.ability(*id))
                    .flat_map(|ability| &ability.programs.continuous)
                    .filter_map(|id| catalog.program(*id))
                    .any(|program| vizier_content_magic::decode_teamwork(program).is_some())
            })
        && choices
            .ordered_objects
            .iter()
            .all(|reference| super::public_cost_object(engine, reference))
}
