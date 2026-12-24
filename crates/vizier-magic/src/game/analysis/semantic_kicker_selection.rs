//! The permanents that paid a kicker cost are public casting history
//! (rules 601.2h and 702.33a).
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::MagicEngine;
use crate::state::{MagicCost, ObjectRole, ObjectState, StackChoices};
use vizier_content_magic::ActivationSourceDisposition;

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
    if choices.times_kicked == 0 || spell.choices != *choices {
        return false;
    }
    let Some(face) = object
        .representation
        .card_like()
        .and_then(|card| engine.card_pack().catalog().face(card.face.face))
    else {
        return false;
    };
    if face.kicker_additional_costs.is_empty() {
        return false;
    }
    let selected = &choices.ordered_objects;
    // One object for each slot of the paid list, each named once.
    crate::game::additional_cost::additional_cost_object_choice_count(
        &face.kicker_additional_costs,
        choices,
        0,
    ) == Some(selected.len())
        && spell
            .cost
            .additional_object_cost_group_count(ActivationSourceDisposition::None)
            == Some(face.kicker_additional_costs.len())
        && selected.iter().enumerate().all(|(index, reference)| {
            !selected[..index].contains(reference) && super::public_cost_object(engine, reference)
        })
}
