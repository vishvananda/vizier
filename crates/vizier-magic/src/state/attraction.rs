//! Cards with an Attraction card back (rule 717).

use vizier_content_magic::DefinitionCatalog;

use super::{
    DesignationKindId, MagicState, ObjectRole, ObjectState, RegionScope, ZoneChangeRequest,
    ZoneDestination, ZoneKind,
};

/// The lit numbers of one physical card, as bits one to six.
pub const ATTRACTION_LIGHTS: DesignationKindId = DesignationKindId(717_001);

/// Whether the object is a physical Attraction card.
pub(crate) fn is_attraction_object(catalog: &DefinitionCatalog, object: &ObjectState) -> bool {
    let attraction = catalog.registries.subtypes.id_for("Attraction");
    object
        .representation
        .card_like()
        .filter(|card| !card.components().is_empty())
        .and_then(super::entity::CardLikeRepresentation::card_definition)
        .and_then(|definition| catalog.card(definition))
        .and_then(|card| catalog.face(card.default_face))
        .zip(attraction)
        .is_some_and(|(face, attraction)| face.type_line.subtypes.contains(&attraction))
}

/// Rule 717.6: an Attraction card that would go to a zone other than the
/// battlefield, exile or the command zone goes to the command zone instead.
pub(super) fn keep_in_command_zone(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    requests: &mut [ZoneChangeRequest],
) {
    for request in requests {
        if !state
            .objects()
            .get(request.object)
            .is_some_and(|object| is_attraction_object(catalog, object))
        {
            continue;
        }
        let ZoneDestination::Move {
            game,
            location,
            role,
            ..
        } = &mut request.destination
        else {
            continue;
        };
        let Some(instance) = state.instances.get(*game) else {
            continue;
        };
        let other_zone = instance.regions.get(location.region).is_some_and(|region| {
            matches!(
                region.kind,
                ZoneKind::Library | ZoneKind::Hand | ZoneKind::Graveyard | ZoneKind::Ante
            )
        });
        if !other_zone {
            continue;
        }
        let Some(command) = instance.regions.iter().find_map(|(id, region)| {
            (region.kind == ZoneKind::Command && region.scope == RegionScope::Shared).then_some(id)
        }) else {
            continue;
        };
        location.region = command;
        location.container = None;
        **role = ObjectRole::ZoneCard;
    }
}
