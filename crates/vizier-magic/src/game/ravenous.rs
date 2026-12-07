//! Casting X belongs to the entering spell's last-known incarnation, not its counters.
use super::ObservedZoneChange;
use crate::game::query::RulesQuery;
use crate::state::{ObjectReference, ObjectRole, VariableId};

pub(super) fn observed_x_at_least(
    query: RulesQuery<'_>,
    observation: &ObservedZoneChange,
    minimum: u32,
) -> bool {
    let role = observation
        .old_lki
        .and_then(|id| query.reference_object(&ObjectReference::LastKnown(id)))
        .map(|object| &object.role);
    let x = match role {
        Some(ObjectRole::Spell(spell)) => spell
            .cost
            .chosen_variables
            .get(&VariableId(0))
            .copied()
            .unwrap_or(crate::state::GameInt::ZERO),
        _ => crate::state::GameInt::ZERO,
    };
    x >= crate::state::GameInt::from(i64::from(minimum))
}
