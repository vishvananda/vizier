//! Public bargain selections are pinned to one paid additional sacrifice.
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
    let ObjectRole::Spell(spell) = &object.role else {
        return false;
    };
    let [reference @ ObjectReference::LastKnown(_)] = choices.ordered_objects.as_slice() else {
        return false;
    };
    let catalog = engine.pack.catalog();
    choices.bargained.is_paid()
        && spell.choices == *choices
        && spell.cost.has_single_additional_object_cost()
        && object
            .representation
            .card_like()
            .and_then(|card| catalog.face(card.face.face))
            .is_some_and(|face| {
                catalog
                    .registries
                    .keywords
                    .id_for("Bargain")
                    .is_some_and(|keyword| face.keywords.contains(&keyword))
            })
        && super::public_cost_object(engine, reference)
}
