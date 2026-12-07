//! Magic's owned commander count source. Control is deliberately irrelevant.
use super::RulesQuery;
use crate::state::{ObjectReference, ObjectRole, ZoneKind};
use vizier_core::PlayerId;

pub(super) fn candidates(query: RulesQuery<'_>, player: PlayerId) -> Option<Vec<ObjectReference>> {
    query.player(player)?;
    let mut result = Vec::new();
    for zone in [ZoneKind::Battlefield, ZoneKind::Command] {
        for &id in query.objects_in(query.location(zone, None)) {
            let object = query.object(id)?;
            if matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
                || query.reference_owner(&ObjectReference::Live(id)) != Some(player)
                || !crate::state::commander::is_commander(query.state, object)
            {
                continue;
            }
            result.push(ObjectReference::Live(id));
            if result.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
                return None;
            }
        }
    }
    Some(result)
}
