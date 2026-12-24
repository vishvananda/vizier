//! CR 702.133: graveyard permission with a mandatory additional card discard and stack-exile replacement.
use super::{MagicEngine, ObjectId, PlayerId};
use crate::CardPack;
use crate::state::ZoneKind;
use vizier_content_magic::{AdditionalCostDefinition, FaceDefId};

// Permission provenance; this marker does not replace the spell's mana cost.
pub(super) const JUMP_START_CAST: crate::state::RuleTag = crate::state::RuleTag(702_133);

pub(super) fn has(pack: &CardPack, face: FaceDefId) -> bool {
    pack.catalog()
        .registries
        .keywords
        .id_for("Jump-start")
        .is_some_and(|keyword| {
            pack.catalog()
                .face(face)
                .is_some_and(|face| face.keywords.contains(&keyword))
        })
}

pub(super) fn can_cast(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    if !engine.object_in_player_region(object, ZoneKind::Graveyard, player)
        || engine.owner(object) != Some(player)
    {
        return false;
    }
    let Some(card) = engine
        .card_definition(object)
        .and_then(|card| engine.pack.catalog().card(card))
    else {
        return false;
    };
    let held = super::casting_abilities::held(engine, object);
    let has = |face| super::casting_abilities::jump_start(&engine.pack, face, held.as_deref());
    engine
        .selected_spell_face(object)
        .map_or_else(|| card.faces.iter().any(|face| has(*face)), has)
}

pub(super) fn discard_cost() -> AdditionalCostDefinition {
    AdditionalCostDefinition::DiscardChosenCard
}

#[cfg(test)]
#[path = "jump_start_tests.rs"]
pub(in crate::game) mod tests;

#[cfg(test)]
#[path = "jump_start_view_tests.rs"]
pub(in crate::game) mod view_tests;
