use super::{EventApplyError, MagicEventKind, MagicState};
pub(super) fn validate(state: &MagicState, kind: &MagicEventKind) -> Result<(), EventApplyError> {
    let MagicEventKind::RoomFullyUnlocked { game, room, player } = kind else {
        unreachable!("Room event reducer dispatch");
    };

    let object = state
        .objects()
        .get(*room)
        .ok_or(EventApplyError::UnknownObject)?;
    if object.game != *game
        || !super::super::room_doors::designated(&object.designations).is_fully_unlocked()
    {
        return Err(EventApplyError::Precondition);
    }
    state
        .instances
        .get(*game)
        .and_then(|game| game.players.get(player))
        .ok_or(EventApplyError::UnknownPlayer)?;
    Ok(())
}

/// Applies the actor-bearing designation transition as one replayable event.
pub(super) fn apply_unlock(
    state: &mut MagicState,
    kind: &MagicEventKind,
) -> Result<(), EventApplyError> {
    let MagicEventKind::RoomDoorsUnlocked {
        game,
        room,
        player,
        before,
        after,
    } = kind
    else {
        unreachable!("Room unlock reducer dispatch");
    };
    let object = state
        .objects()
        .get(*room)
        .ok_or(EventApplyError::UnknownObject)?;
    if object.game != *game
        || !matches!(&object.role, super::super::ObjectRole::Permanent(permanent) if !permanent.phased_out)
    {
        return Err(EventApplyError::Precondition);
    }
    state
        .instances
        .get(*game)
        .and_then(|game| game.players.get(player))
        .ok_or(EventApplyError::UnknownPlayer)?;
    validate_unlock_designations(before, after, *player).ok_or(EventApplyError::Precondition)?;
    let before_shared = super::super::SharedDesignationSet::from_vec(before.clone());
    let after_shared = super::super::SharedDesignationSet::from_vec(after.clone());
    super::apply_object_designations(state, *room, &before_shared, &after_shared)
}

/// Validate the replayable delta before applying it to the live object.
fn validate_unlock_designations(
    before: &[super::super::DesignationState],
    after: &[super::super::DesignationState],
    player: vizier_core::PlayerId,
) -> Option<super::super::room_doors::RoomUnlockTransition> {
    let room_kind = super::super::room_doors::ROOM_DOORS_DESIGNATION;
    let room_before: Vec<_> = before
        .iter()
        .filter(|value| value.kind == room_kind)
        .collect();
    let room_after: Vec<_> = after
        .iter()
        .filter(|value| value.kind == room_kind)
        .collect();
    if room_before.len() > 1 || room_after.len() != 1 {
        return None;
    }
    let valid_designation = |value: &super::super::DesignationState| {
        value.slot == 0
            && value.source == super::super::RulesSource::Rule(super::super::room_doors::ROOM_RULE)
            && value.duration == super::super::Duration::Permanent
            && matches!(value.value, super::super::TypedValue::Integer(bits) if super::super::RoomDoors::from_bits(bits.get()).is_some())
    };
    if !room_before.iter().all(|value| valid_designation(value))
        || !valid_designation(room_after[0])
    {
        return None;
    }
    let mut expected = before.to_vec();
    if let Some(position) = before.iter().position(|value| value.kind == room_kind) {
        expected[position].value = room_after[0].value.clone();
    } else {
        expected.push(room_after[0].clone());
    }
    if expected != after {
        return None;
    }
    let old = super::super::room_doors::designated(before);
    let new = super::super::room_doors::designated(after);
    super::super::room_doors::RoomUnlockTransition::from_doors(old, new, player)
}

#[cfg(test)]
mod tests {
    use super::validate_unlock_designations;
    use crate::state::{
        DesignationOccurrenceId, DesignationState, Duration, RuleTag, RulesSource, Timestamp,
        TypedValue,
    };
    use vizier_core::PlayerId;

    fn doors(bits: i64) -> DesignationState {
        DesignationState {
            id: DesignationOccurrenceId(1),
            kind: crate::state::room_doors::ROOM_DOORS_DESIGNATION,
            slot: 0,
            value: TypedValue::Integer(bits.into()),
            source: RulesSource::Rule(crate::state::room_doors::ROOM_RULE),
            created_at: Timestamp(1),
            duration: Duration::Permanent,
        }
    }

    #[test]
    fn unlock_designations_reject_noop_relock_and_unrelated_changes() {
        let actor = PlayerId(7);
        let left = doors(1);
        let both = doors(3);
        let transition = validate_unlock_designations(
            std::slice::from_ref(&left),
            std::slice::from_ref(&both),
            actor,
        )
        .unwrap();
        assert_eq!(transition.player, actor);
        assert!(transition.change.fully_unlocked);
        assert!(
            validate_unlock_designations(
                std::slice::from_ref(&left),
                std::slice::from_ref(&left),
                actor
            )
            .is_none()
        );
        assert!(
            validate_unlock_designations(
                std::slice::from_ref(&both),
                std::slice::from_ref(&left),
                actor
            )
            .is_none()
        );
        let mut unrelated = both.clone();
        unrelated.source = RulesSource::Rule(RuleTag(0));
        assert!(
            validate_unlock_designations(std::slice::from_ref(&left), &[unrelated], actor)
                .is_none()
        );
        let mut other = left.clone();
        other.kind = crate::state::DesignationKindId(31);
        assert!(validate_unlock_designations(&[left.clone(), other], &[both], actor).is_none());
        assert!(validate_unlock_designations(&[], &[left], actor).is_some());
    }
}
