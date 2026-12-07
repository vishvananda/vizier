//! A Commander return opportunity belongs to the new zone incarnation.
use super::{
    DesignationKindId, Duration, MagicState, ObjectRole, ObjectState, RuleTag, RulesSource,
    TypedValue, ZoneKind, is_commander,
};
use crate::state::{DesignationOccurrenceId, DesignationState, ZoneChangeError};

pub(crate) const COMMANDER_RETURN_RULE: RuleTag = RuleTag(903_009);
pub(crate) const COMMANDER_RETURN_ARRIVAL: DesignationKindId = DesignationKindId(903_009);

pub(crate) fn return_answer(row: &DesignationState) -> Option<bool> {
    if row.kind == COMMANDER_RETURN_ARRIVAL
        && row.slot == 0
        && row.source == RulesSource::Rule(COMMANDER_RETURN_RULE)
        && row.duration == Duration::Permanent
        && let TypedValue::Bool(accepted) = row.value
    {
        return Some(accepted);
    }
    None
}

pub(in crate::state) fn mark(
    state: &MagicState,
    object: &mut ObjectState,
) -> Result<(), ZoneChangeError> {
    if !matches!(object.role, ObjectRole::ZoneCard)
        || !matches!(
            state
                .instances
                .region_kind(object.game, object.location.region),
            Some(ZoneKind::Graveyard | ZoneKind::Exile)
        )
        || !is_commander(state, object)
    {
        return Ok(());
    }
    let ordinal = object
        .designations
        .iter()
        .map(|row| row.id.0)
        .max()
        .unwrap_or(0);
    object.designations.push(DesignationState {
        id: DesignationOccurrenceId(
            ordinal
                .checked_add(1)
                .ok_or(ZoneChangeError::IdentityExhausted)?,
        ),
        kind: COMMANDER_RETURN_ARRIVAL,
        slot: 0,
        value: TypedValue::Bool(false),
        source: RulesSource::Rule(COMMANDER_RETURN_RULE),
        created_at: state.next_timestamp,
        duration: Duration::Permanent,
    });
    Ok(())
}
