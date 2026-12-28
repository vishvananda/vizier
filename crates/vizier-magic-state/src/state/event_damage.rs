use super::{
    BTreeMap, DamageEvent, EventApplyError, EventSeq, GameInstanceId, GameInt, MagicState,
    ObjectId, ObjectReference, ObjectRole, PlayerId, ZoneChangeBatch,
    apply_zone_change_batch_in_event,
};

pub(super) fn apply_cards_drawn(
    state: &mut MagicState,
    game: GameInstanceId,
    player: PlayerId,
    cards: &ZoneChangeBatch,
) -> Result<(), EventApplyError> {
    let player = state
        .instances
        .get(game)
        .and_then(|instance| instance.players.get(&player))
        .ok_or(EventApplyError::UnknownPlayer)?;
    if cards.game != game
        || cards.transitions.is_empty()
        || cards.transitions.iter().any(|transition| {
            transition.from.location.region != player.regions.library
                || transition.from.location.container.is_some()
                || transition.successors.len() != 1
                || transition.successors[0].to.location.region != player.regions.hand
                || transition.successors[0].to.location.container.is_some()
        })
    {
        return Err(EventApplyError::InvalidDraw);
    }
    apply_zone_change_batch_in_event(state, cards).map_err(EventApplyError::Zone)
}

#[path = "event_damage_completion.rs"]
mod completion;

pub(super) fn apply_damage(
    state: &mut MagicState,
    event: EventSeq,
    damage: &DamageEvent,
) -> Result<(), EventApplyError> {
    vizier_engine::damage::complete(&mut completion::Rules { state, event }, damage)?;
    super::super::commander::record_combat_damage(state, damage)
}

pub(super) fn damage_source_game(
    state: &MagicState,
    source: &ObjectReference,
) -> Result<GameInstanceId, EventApplyError> {
    match source {
        ObjectReference::Live(object) => state
            .objects()
            .get(*object)
            .map(|value| value.game)
            .ok_or(EventApplyError::InvalidDamageSource),
        ObjectReference::LastKnown(last_known) => state
            .last_known
            .get(*last_known)
            .map(|value| value.game)
            .ok_or(EventApplyError::InvalidDamageSource),
    }
}

pub(super) fn add_damage_total<K: Ord>(
    totals: &mut BTreeMap<K, GameInt>,
    key: K,
    amount: GameInt,
) -> Result<(), EventApplyError> {
    if amount <= GameInt::ZERO {
        return Err(EventApplyError::InvalidDamage);
    }
    let before = totals.get(&key).copied().unwrap_or(GameInt::ZERO);
    let after = before
        .checked_add(amount)
        .map_err(|_| EventApplyError::DamageOverflow)?;
    totals.insert(key, after);
    Ok(())
}

pub(super) fn validate_damage_totals(
    state: &MagicState,
    players: &BTreeMap<(GameInstanceId, PlayerId), GameInt>,
    objects: &BTreeMap<ObjectId, GameInt>,
) -> Result<(), EventApplyError> {
    for ((game, player), amount) in players {
        state
            .instances
            .get(*game)
            .and_then(|instance| instance.players.get(player))
            .ok_or(EventApplyError::UnknownPlayer)?
            .life
            .checked_sub(*amount)
            .map_err(|_| EventApplyError::DamageOverflow)?;
    }
    for (object, amount) in objects {
        let ObjectRole::Permanent(permanent) = &state
            .objects()
            .get(*object)
            .ok_or(EventApplyError::UnknownObject)?
            .role
        else {
            return Err(EventApplyError::WrongObjectRole);
        };
        permanent
            .damage
            .marked
            .checked_add(*amount)
            .map_err(|_| EventApplyError::DamageOverflow)?;
    }
    Ok(())
}
