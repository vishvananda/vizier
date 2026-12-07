//! The public blitz announcement discloses exactly its paid discard snapshot.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::MagicEngine;
use crate::state::MagicCost as _;
use crate::state::{BlitzCost, CastMethod, LastKnownId, ObjectReference, ObjectRole, ObjectState};

pub(super) fn paid_discard(engine: &MagicEngine, object: &ObjectState) -> Option<LastKnownId> {
    let spell = match &object.role {
        ObjectRole::Spell(spell) => spell,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return None,
    };
    let [ObjectReference::LastKnown(id)] = spell.choices.ordered_objects.as_slice() else {
        return None;
    };
    if spell.cast_via != CastMethod::Alternative(super::blitz::BLITZ_CAST)
        || spell.choices.blitzed != BlitzCost::Paid
        || !spell.cost.has_single_additional_object_cost()
    {
        return None;
    }
    let face = object.representation.card_like()?.face.face;
    let mechanic = engine.pack.catalog().registries.mechanics.id_for("blitz")?;
    let definition = engine.pack.catalog().face(face)?;
    engine
        .pack
        .abilities(definition.card)
        .iter()
        .any(|ability| {
            ability.mechanic == mechanic
                && ability.additional_costs
                    == [vizier_content_magic::AdditionalCostDefinition::DiscardChosenCard]
        })
        .then_some(*id)
}

pub(super) fn public_selection(
    engine: &MagicEngine,
    object: &ObjectState,
    choices: &crate::state::StackChoices,
) -> bool {
    let spell = match &object.role {
        ObjectRole::Spell(spell) => spell,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return false,
    };
    spell.choices == *choices
        && paid_discard(engine, object).is_some_and(|id| engine.public_discard_cost_snapshot(id))
}
