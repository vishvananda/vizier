//! A public modal announcement discloses exactly the cards discarded to escalate.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::MagicEngine;
use crate::state::{LastKnownId, MagicCost as _, ObjectReference, ObjectRole, ObjectState};
use vizier_content_magic::{ActivationSourceDisposition, AdditionalCostDefinition};

pub(super) fn paid_discard(engine: &MagicEngine, object: &ObjectState, id: LastKnownId) -> bool {
    let spell = match &object.role {
        ObjectRole::Spell(spell) => spell,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return false,
    };
    let Some(card) = object.representation.card_like() else {
        return false;
    };
    let Some(definition) = engine
        .pack
        .spell_ability_definition_for_face(card.face.face)
    else {
        return false;
    };
    let Some(choice) = &definition.mode_choice else {
        return false;
    };
    if !super::decision_modes::valid_choice(Some(choice), &spell.choices.modes) {
        return false;
    }
    let Some(cost) = &choice.escalate else {
        return false;
    };
    let count = spell.choices.modes.len().saturating_sub(1);
    let selected = &spell.choices.ordered_objects;
    cost.additional_costs == [AdditionalCostDefinition::DiscardChosenCard]
        && definition.additional_costs.is_empty()
        && count > 0
        && selected.len() == count
        && spell
            .cost
            .additional_object_cost_group_count(ActivationSourceDisposition::None)
            == Some(count)
        && selected.contains(&ObjectReference::LastKnown(id))
        && selected
            .iter()
            .enumerate()
            .all(|(index, reference)| match reference {
                ObjectReference::Live(_) => false,
                ObjectReference::LastKnown(_) => !selected[..index].contains(reference),
            })
}
