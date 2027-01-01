//! Face-local permission to cast from a graveyard by discarding cards.
use super::{MagicEngine, ObjectId, PlayerId};
use crate::CardPack;
use crate::state::ZoneKind;
use vizier_content_magic::{AdditionalCostDefinition, FaceDefId};

pub(super) const GRAVEYARD_DISCARD_CAST: crate::state::RuleTag = crate::state::RuleTag(702_999);

pub(super) fn has(pack: &CardPack, face: FaceDefId) -> bool {
    count(pack, face).is_some()
}

pub(super) fn count(pack: &CardPack, face: FaceDefId) -> Option<usize> {
    Some(pack.catalog().face(face)?.graveyard_discard_permission? as usize)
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

pub(super) fn discard_cost() -> AdditionalCostDefinition {
    AdditionalCostDefinition::DiscardChosenCard
}

pub(super) fn any_discard_permission(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> bool {
    can_cast(engine, object, player)
        || super::jump_start::can_cast(engine, object, player)
        || super::retrace::can_cast(engine, object, player)
}

pub(super) fn selected_cost(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<(AdditionalCostDefinition, usize)> {
    use crate::state::CastMethod;
    if !engine.object_in_player_region(object, crate::state::ZoneKind::Graveyard, player) {
        return None;
    }
    match super::cast_method::select(engine, object, player, None) {
        CastMethod::Alternative(rule) if rule == GRAVEYARD_DISCARD_CAST => {
            let face = engine.selected_spell_face(object)?;
            Some((discard_cost(), count(&engine.pack, face)?))
        }
        CastMethod::Alternative(rule) if rule == super::jump_start::JUMP_START_CAST => {
            Some((super::jump_start::discard_cost(), 1))
        }
        CastMethod::Alternative(rule) if rule == super::retrace::RETRACE_CAST => {
            Some((super::retrace::land_cost(), 1))
        }
        CastMethod::Normal | CastMethod::Copy | CastMethod::Alternative(_) => None,
    }
}
