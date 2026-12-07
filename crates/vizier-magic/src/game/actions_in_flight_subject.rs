//! Subject checks shared by checkpoint admission for resolution choices.
use super::{MagicEngine, ObjectId, ObjectRole};

pub(super) fn valid_damage_order_subject(
    engine: &MagicEngine,
    in_flight: &super::super::in_flight::InFlightAction,
    object: ObjectId,
) -> bool {
    engine
        .rules_query()
        .resolution_object(object)
        .is_some_and(|state| {
            matches!(state.role, ObjectRole::StackAbility(_))
                || (in_flight.evaluation.is_some() && matches!(state.role, ObjectRole::Spell(_)))
        })
}
