use vizier_core::PlayerId;

use super::super::in_flight::InFlightStage;
use super::super::{MagicEngine, ViewerProjection, VisibleProliferateDecision};

#[cold]
#[inline(never)]
pub(super) fn project(
    engine: &MagicEngine,
    viewer: PlayerId,
    projection: &mut ViewerProjection,
) -> Option<VisibleProliferateDecision> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.address != engine.rules_query().address() {
        return None;
    }
    let InFlightStage::ProliferateChoice { objects, players } = &cursor.stage else {
        return None;
    };
    let authority = engine.decision_authority(cursor.decision_player)?;
    (authority == viewer).then(|| {
        let mut objects: Vec<_> = objects.iter().map(|id| projection.handle(*id)).collect();
        objects.sort_unstable();
        VisibleProliferateDecision {
            id: cursor.decision,
            revision: cursor.decision_revision,
            subject: cursor.decision_player,
            authority,
            objects,
            players: players.clone(),
        }
    })
}
