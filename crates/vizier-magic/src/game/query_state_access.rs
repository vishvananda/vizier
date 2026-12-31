use vizier_core::{ObjectId, PlayerId};

use crate::state::{
    CardSubstrate, ComponentOwner, GameInstanceState, ObjectLocation, ObjectReference,
    Representation, ZoneKind,
};

pub(in crate::game) fn active_game(state: &crate::state::MagicState) -> &GameInstanceState {
    state.active_instance()
}

pub(in crate::game) fn active_flow_id(state: &crate::state::MagicState) -> crate::state::FlowId {
    state.active_flow_address().flow
}

pub(in crate::game) fn players_are_opponents(
    state: &crate::state::MagicState,
    left: PlayerId,
    right: PlayerId,
) -> bool {
    crate::state::players_are_opponents(state.active_instance(), left, right)
}

#[inline]
pub(in crate::game) fn location(
    state: &crate::state::MagicState,
    kind: ZoneKind,
    player: Option<PlayerId>,
) -> ObjectLocation {
    optional_location(state, kind, player).expect("required region invariant")
}

#[inline]
pub(in crate::game::query) fn optional_location(
    state: &crate::state::MagicState,
    kind: ZoneKind,
    player: Option<PlayerId>,
) -> Option<ObjectLocation> {
    state.active_location(kind, player)
}

#[inline]
pub(in crate::game) fn objects_in(
    state: &crate::state::MagicState,
    location: ObjectLocation,
) -> &[ObjectId] {
    state
        .active_objects_in(location)
        .expect("region and container invariant")
}

/// Count observers read every battlefield in this game, including its
/// containers. Phased-out permanents stay in their zone but do not count.
/// Only use this traversal for order-independent observations.
pub(in crate::game) fn active_permanents(
    state: &crate::state::MagicState,
    checked: bool,
) -> impl Iterator<Item = ObjectId> + '_ {
    let candidates = || {
        state
            .instances
            .get(state.active_game_id())
            .into_iter()
            .flat_map(|game| game.regions.iter())
            .filter(|(_, region)| region.kind == ZoneKind::Battlefield)
            .flat_map(|(_, region)| {
                region.loose_objects.iter().chain(
                    region
                        .containers
                        .iter()
                        .flat_map(|(_, container)| &container.objects),
                )
            })
            .copied()
            .filter(move |id| state.active_object(*id).is_some_and(counts_as_permanent))
    };
    if checked {
        let mut indexed: Vec<_> = candidates().collect();
        let mut reference: Vec<_> = state
            .active_objects()
            .filter_map(|(id, object)| counts_as_permanent(object).then_some(id))
            .collect();
        indexed.sort_unstable();
        reference.sort_unstable();
        assert_eq!(indexed, reference, "active battlefield membership");
    }
    candidates()
}

fn counts_as_permanent(object: &crate::state::ObjectState) -> bool {
    matches!(&object.role, crate::state::ObjectRole::Permanent(permanent) if !permanent.phased_out)
}

pub(in crate::game) fn owner_of_object(
    state: &crate::state::MagicState,
    object: &crate::state::ObjectState,
) -> Option<PlayerId> {
    if let crate::state::ObjectRole::StackAbility(ability) = &object.role {
        return Some(ability.owner);
    }
    match &object.representation {
        Representation::CardLike(card_like)
            if matches!(&card_like.substrate, CardSubstrate::Components { .. }) =>
        {
            let component = state.components.get(*card_like.components().first()?)?;
            match component.owner {
                ComponentOwner::Player(player) => Some(player),
                ComponentOwner::Binding(binding) => state
                    .owner_bindings
                    .get(binding)
                    .map(|binding| binding.effective_owner),
            }
        }
        Representation::CardLike(card_like) => card_like.intrinsic_owner(),
        Representation::InherentAbility(ability) => Some(ability.controller),
        Representation::Emblem { owner, .. } => Some(*owner),
        Representation::Ability { source, .. } => reference_owner(state, source),
    }
}

pub(in crate::game) fn owner(
    state: &crate::state::MagicState,
    object: ObjectId,
) -> Option<PlayerId> {
    owner_of_object(state, state.objects().get(object)?)
}

pub(in crate::game) fn reference_owner(
    state: &crate::state::MagicState,
    reference: &ObjectReference,
) -> Option<PlayerId> {
    match reference {
        ObjectReference::Live(object) => owner(state, *object),
        ObjectReference::LastKnown(last_known) => state
            .last_known
            .get(*last_known)
            .map(|value| value.effective_owner),
    }
}
