//! Casting X belongs to the entering spell's last-known incarnation, not its counters.
use super::ObservedZoneChange;
use crate::game::query::RulesQuery;
use crate::state::{ObjectReference, ObjectRole, VariableId};

pub(in crate::game::triggers) fn observed_x(
    query: RulesQuery<'_>,
    observation: &ObservedZoneChange,
) -> crate::state::GameInt {
    let role = observation
        .old_lki
        .and_then(|id| query.reference_object(&ObjectReference::LastKnown(id)))
        .map(|object| &object.role);
    match role {
        Some(ObjectRole::Spell(spell)) => spell
            .cost
            .chosen_variables
            .get(&VariableId(0))
            .copied()
            .unwrap_or(crate::state::GameInt::ZERO),
        _ => crate::state::GameInt::ZERO,
    }
}
