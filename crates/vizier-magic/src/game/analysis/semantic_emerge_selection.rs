//! Emerge's paid creature sacrifice is public casting history, including retained spells.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::MagicEngine;
use crate::state::{MagicCost, ObjectReference, ObjectRole, ObjectState, StackChoices};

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
    let catalog = engine.card_pack().catalog();
    // Offering sacrifices its permanent through the same election (702.48).
    let mechanics = [
        catalog.registries.mechanics.id_for("emerge"),
        catalog.registries.mechanics.id_for("offering"),
    ];
    choices.emerged.is_paid()
        && spell.choices == *choices
        && spell.cost.has_single_additional_object_cost()
        && object
            .representation
            .card_like()
            .and_then(|card| catalog.face(card.face.face))
            .is_some_and(|face| {
                face.abilities
                    .iter()
                    .filter_map(|id| catalog.ability(*id))
                    .any(|ability| {
                        mechanics.contains(&Some(ability.mechanic)) && ability.activation.is_some()
                    })
            })
        && super::public_cost_object(engine, reference)
}
