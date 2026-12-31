use super::MatchingStaticContribution;
use crate::state::{CurrentCharacteristics, MagicState, TypedValue};
use vizier_content_magic::StaticOperation;
use vizier_core::{ObjectId, PlayerId};

fn unique_monarch_controller(players: impl Iterator<Item = (PlayerId, bool)>) -> Option<PlayerId> {
    let mut monarch = None;
    for (player, has_designation) in players {
        if has_designation && monarch.replace(player).is_some() {
            return None;
        }
    }
    monarch
}

pub(super) fn apply(
    state: &MagicState,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
) -> bool {
    crate::state::note_read(crate::state::MemoReads::PLAYER_STATE);
    let Some(game_id) = state.objects().get(object).map(|object| object.game) else {
        return false;
    };
    let Some(game) = state.instances.get(game_id) else {
        return false;
    };
    let Some(recipient) = unique_monarch_controller(game.players.iter().map(|(player, state)| {
        (
            *player,
            state.designations.iter().any(|designation| {
                designation.kind == crate::state::MONARCH_DESIGNATION
                    && designation.value == TypedValue::Bool(true)
            }),
        )
    })) else {
        return false;
    };
    super::controller::apply_control(state, object, current, recipient)
}

/// Whether the operation is one of layer 2 (rule 613.1b).
pub(super) const fn sets_controller(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::SetControllerToSourceController | StaticOperation::SetControllerToMonarch
    )
}

/// Control-layer dispatch shares the same controller validation for both rules.
pub(super) fn apply_contribution(
    state: &MagicState,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    contribution: &MatchingStaticContribution<'_>,
) -> bool {
    match contribution.operation {
        StaticOperation::SetControllerToSourceController => {
            super::controller::apply_control(state, object, current, contribution.source_controller)
        }
        StaticOperation::SetControllerToMonarch => apply(state, object, current),
        _ => false,
    }
}

/// Static and resolved control effects share layer two and timestamp order.
pub(super) fn apply_in_timestamp_order(
    query: &mut super::CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    contributions: &[MatchingStaticContribution<'_>],
    mut since: Option<&mut crate::state::Timestamp>,
) -> Result<bool, super::CharacteristicError> {
    let Some(crate::state::ObjectRole::Permanent(permanent)) =
        query.state.objects().get(object).map(|object| &object.role)
    else {
        return Ok(false);
    };
    let prior = current.controller;
    current.controller = Some(permanent.base_controller);
    if let Some(since) = since.as_deref_mut() {
        *since = permanent.controlled_since;
    }
    let mut native = Vec::new();
    for part in super::layer_order::ordered_applicable_effects(query.state, object)? {
        if part.layer == crate::state::ContinuousLayer::Control
            && query
                .rules
                .control_recipient(part.operation, part.captures)?
                .is_some()
        {
            native.push(part);
        }
    }
    let mut native = native.into_iter().peekable();
    for contribution in contributions
        .iter()
        .filter(|contribution| sets_controller(&contribution.operation))
    {
        while native
            .peek()
            .is_some_and(|part| part.timestamp <= contribution.timestamp)
        {
            let part = native.next().expect("peeked control part");
            apply_native(query, object, current, &part, since.as_deref_mut())?;
        }
        if contribution.condition_holds(query)?
            && super::static_source_abilities::keeps_contribution(query, contribution)?
        {
            let before = current.controller;
            apply_contribution(query.state, object, current, contribution);
            if current.controller != before
                && let Some(since) = since.as_deref_mut()
            {
                *since = (*since).max(contribution.timestamp);
            }
        }
    }
    for part in native {
        apply_native(query, object, current, &part, since.as_deref_mut())?;
    }
    Ok(current.controller != prior)
}

fn apply_native(
    query: &super::CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    part: &super::layer_order::ApplicableEffectPart<'_>,
    since: Option<&mut crate::state::Timestamp>,
) -> Result<(), super::CharacteristicError> {
    let prior = current.controller;
    super::effect_application::CharacteristicEffectApplication {
        state: query.state,
        catalog: query.catalog,
        rules: query.rules,
        object,
    }
    .apply(std::slice::from_ref(part), current, None)?;
    if current.controller != prior
        && let Some(since) = since
    {
        *since = (*since).max(part.timestamp);
    }
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::{PlayerId, unique_monarch_controller};

    #[cfg_attr(test, test)]
    pub fn monarch_control_tracks_the_unique_designated_player() {
        assert_eq!(
            unique_monarch_controller([(PlayerId(1), true), (PlayerId(2), false)].into_iter()),
            Some(PlayerId(1))
        );
        assert_eq!(
            unique_monarch_controller([(PlayerId(1), false)].into_iter()),
            None
        );
        assert_eq!(
            unique_monarch_controller([(PlayerId(1), true), (PlayerId(2), true)].into_iter()),
            None
        );
    }
}
