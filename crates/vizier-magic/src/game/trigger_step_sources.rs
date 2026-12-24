//! Objects whose abilities may observe a step boundary.

use vizier_core::ObjectId;

use super::ZoneKind;
use crate::game::query::RulesQuery;
use crate::state::ObjectRole;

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
                    region.kind != ZoneKind::Command
                        || query.object(*object).is_some_and(|state| {
                            matches!(state.role, crate::state::ObjectRole::Emblem { .. })
                        })
                })
            }),
    )
}

/// Live emblems in the shared command region, in canonical zone order.
pub(in crate::game) fn emblems(query: RulesQuery<'_>) -> impl Iterator<Item = ObjectId> + '_ {
    query
        .optional_location(ZoneKind::Command, None)
        .into_iter()
        .flat_map(move |location| query.objects_in(location))
        .copied()
        .filter(move |id| {
            query
                .object(*id)
                .is_some_and(|object| matches!(object.role, ObjectRole::Emblem { .. }))
        })
}
