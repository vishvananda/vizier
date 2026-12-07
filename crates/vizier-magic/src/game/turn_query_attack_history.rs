//! Queries for restrictions that remember the affected permanent's last attack.

use vizier_core::ObjectId;

use super::query::RulesQuery;
use crate::state::ObjectRole;

pub(super) fn object_attacked_during_controllers_last_turn(
    rules: &RulesQuery<'_>,
    object: ObjectId,
) -> bool {
    let Some(controller) = rules.controller(object) else {
        return false;
    };
    let last_declared_turn = rules.object(object).and_then(|state| {
        let ObjectRole::Permanent(permanent) = &state.role else {
            return None;
        };
        permanent.last_declared_attacker_turn
    });
    last_declared_turn == rules.previous_completed_turn(controller)
}
