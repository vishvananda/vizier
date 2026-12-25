//! Objects whose abilities may observe a step boundary.

use vizier_content_magic::CardDefId;
use vizier_core::{ObjectId, PlayerId};

use super::ZoneKind;
use crate::game::query::RulesQuery;

pub(super) fn iter(query: RulesQuery<'_>) -> impl Iterator<Item = ObjectId> + '_ {
    let battlefield = query.location(ZoneKind::Battlefield, None);
    // Graveyard, exile and emblem sources still observe the transition.
    let permanents = query.battlefield_ability_sources(battlefield);
    permanents.iter().copied().chain(
        query
            .active_game()
            .regions
            .values()
            .iter()
            .filter(|region| {
                matches!(
                    region.kind,
                    ZoneKind::Graveyard | ZoneKind::Exile | ZoneKind::Command
                )
            })
            .flat_map(move |region| {
                region.loose_objects.iter().copied().filter(move |object| {
                    region.kind != ZoneKind::Command || command_source(query, *object).is_some()
                })
            }),
    )
}

/// The controller and the card of a source in the command zone: an emblem,
/// a face-up scheme or plane, or a commander. A commander has the abilities
/// that name that zone (rule 113.6b), and its owner controls them (rule
/// 109.5). The zones of each ability select what observes.
pub(in crate::game) fn command_source(
    query: RulesQuery<'_>,
    id: ObjectId,
) -> Option<(PlayerId, CardDefId)> {
    crate::game::variant_deck::command_source(query, id).or_else(|| commander(query, id))
}

fn commander(query: RulesQuery<'_>, id: ObjectId) -> Option<(PlayerId, CardDefId)> {
    let object = query.object(id)?;
    let region = query.active_game().regions.get(object.location.region)?;
    (region.kind == ZoneKind::Command
        && matches!(object.role, crate::state::ObjectRole::ZoneCard)
        && query.object_is_commander(id))
    .then_some(())?;
    Some((query.owner(id)?, query.card_definition(id)?))
}

/// The cards of the command zone that are commanders. The work is linear in
/// the command zone.
pub(in crate::game) fn commanders(query: RulesQuery<'_>) -> impl Iterator<Item = ObjectId> + '_ {
    query
        .optional_location(ZoneKind::Command, None)
        .into_iter()
        .flat_map(move |location| query.objects_in(location))
        .copied()
        .filter(move |id| commander(query, *id).is_some())
}

/// Live emblems, face-up schemes and face-up planes in the shared command
/// region, in canonical zone order.
pub(in crate::game) fn command_zone(query: RulesQuery<'_>) -> impl Iterator<Item = ObjectId> + '_ {
    query
        .optional_location(ZoneKind::Command, None)
        .into_iter()
        .flat_map(move |location| query.objects_in(location))
        .copied()
        .filter(move |id| crate::game::variant_deck::command_source(query, *id).is_some())
}

/// The face-up schemes and planes. Their abilities function in the command
/// zone as those of permanents do on the battlefield (rules 901.7 and 904.8).
/// An emblem has its own readers. The work is linear in the command zone.
pub(in crate::game) fn face_up_cards(query: RulesQuery<'_>) -> impl Iterator<Item = ObjectId> + '_ {
    command_zone(query).filter(move |id| {
        query
            .object(*id)
            .is_some_and(|object| matches!(object.role, crate::state::ObjectRole::ZoneCard))
    })
}
