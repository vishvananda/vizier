//! Rule-owned group choices validate their live domain through their own owner.
use super::{EngineFault, MagicEngine, ObjectGroupChoiceKind, in_flight};
pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &in_flight::InFlightAction,
    offered: &in_flight::ObjectGroupChoiceSpec,
) -> Option<Result<(), EngineFault>> {
    if crate::game::enlist_attack::is_pending(engine, cursor) {
        return Some(crate::game::enlist_attack::validate(engine, cursor));
    }
    if crate::game::exert_attack::is_pending(engine, cursor) {
        return Some(crate::game::exert_attack::validate(engine, cursor));
    }
    (offered.kind == ObjectGroupChoiceKind::MiracleReveal).then(|| {
        offered
            .source
            .ok_or(EngineFault::InvalidInFlightCursor)
            .and_then(|card| crate::game::miracle::draw::validate(engine, cursor, card))
    })
}
