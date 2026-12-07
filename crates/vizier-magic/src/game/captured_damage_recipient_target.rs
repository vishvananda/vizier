//! A creature target controlled by the player captured in a damage observation.

use super::query::RulesQuery;
use crate::state::{ObjectRole, TargetRef};
use vizier_core::PlayerId;

pub(super) fn matches(
    query: RulesQuery<'_>,
    target: &TargetRef,
    observation: Option<(PlayerId, i64)>,
) -> bool {
    let (TargetRef::Object(object), Some((player, _))) = (target, observation) else {
        return false;
    };
    let Some(state) = query.object(*object) else {
        return false;
    };
    if !matches!(state.role, ObjectRole::Permanent(_)) || query.controller(*object) != Some(player)
    {
        return false;
    }
    let Some(creature_type) = query.pack.creature_type() else {
        return false;
    };
    query
        .current_characteristics(*object)
        .is_ok_and(|current| current.type_line.card_types.contains(&creature_type))
}
