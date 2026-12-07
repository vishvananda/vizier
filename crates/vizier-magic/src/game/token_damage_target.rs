//! The exact player and amount belong to one grouped damage observation.
use super::query::RulesQuery;
use crate::state::{ObjectReference, ObjectRole, TargetRef, TypedValue, ZoneKind};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn captured(values: &[TypedValue]) -> Option<(PlayerId, i64)> {
    match values {
        [TypedValue::Player(player), TypedValue::Integer(amount)] if amount.get() > 0 => {
            Some((*player, amount.get()))
        }
        _ => None,
    }
}

pub(super) fn for_stack(query: RulesQuery<'_>, object: ObjectId) -> Option<(PlayerId, i64)> {
    match &query.resolution_object(object)?.role {
        ObjectRole::StackAbility(ability) => captured(&ability.captured),
        _ => None,
    }
}

pub(super) fn matches(
    query: RulesQuery<'_>,
    target: &TargetRef,
    observation: Option<(PlayerId, i64)>,
) -> bool {
    let (TargetRef::Object(object), Some((player, damage))) = (target, observation) else {
        return false;
    };
    let Some(state) = query.object(*object) else {
        return false;
    };
    let Some(definition) = query.card_definition(*object) else {
        return false;
    };
    matches!(state.role, ObjectRole::ZoneCard)
        && state.location == query.location(ZoneKind::Graveyard, Some(player))
        && (query.pack.is_card_type(definition, "Instant")
            || query.pack.is_card_type(definition, "Sorcery"))
        && query.object_reference_mana_value(&ObjectReference::Live(*object)) == Some(damage.into())
}
