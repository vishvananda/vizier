//! CR 702.81: graveyard permission with a mandatory additional land discard.
use super::{MagicEngine, ObjectId, PlayerId};
use crate::CardPack;
use crate::state::ZoneKind;
use vizier_content_magic::{AdditionalCostDefinition, FaceDefId, PermanentType};

// Permission provenance; this marker does not replace the spell's mana cost.
pub(super) const RETRACE_CAST: crate::state::RuleTag = crate::state::RuleTag(70_281);

pub(super) fn has(pack: &CardPack, face: FaceDefId) -> bool {
    pack.retrace_keyword.is_some_and(|keyword| {
        pack.catalog()
            .face(face)
            .is_some_and(|face| face.keywords.contains(&keyword))
    })
}

pub(super) fn can_cast(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    engine.object_in_player_region(object, ZoneKind::Graveyard, player)
        && engine.owner(object) == Some(player)
        && engine
            .card_definition(object)
            .and_then(|card| engine.pack.catalog().card(card))
            .is_some_and(|card| {
                engine.selected_spell_face(object).map_or_else(
                    || card.faces.iter().any(|face| has(&engine.pack, *face)),
                    |face| has(&engine.pack, face),
                )
            })
}

pub(super) fn land_cost() -> AdditionalCostDefinition {
    AdditionalCostDefinition::DiscardPermanentsOfType {
        count: 1,
        permanent_type: PermanentType::Land,
    }
}

#[cfg(test)]
#[path = "retrace_tests.rs"]
pub(in crate::game) mod tests;
