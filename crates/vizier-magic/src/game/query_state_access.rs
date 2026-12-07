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

fn active_context(state: &crate::state::MagicState) -> crate::state::FlowContext<'_> {
    state.active_flow_context().expect("active flow invariant")
}

pub(in crate::game) fn players_are_opponents(
    state: &crate::state::MagicState,
    left: PlayerId,
    right: PlayerId,
) -> bool {
    crate::state::players_are_opponents(state.active_instance(), left, right)
}

pub(in crate::game) fn location(
    state: &crate::state::MagicState,
    kind: ZoneKind,
    player: Option<PlayerId>,
) -> ObjectLocation {
    optional_location(state, kind, player).expect("required region invariant")
}

pub(in crate::game::query) fn optional_location(
    state: &crate::state::MagicState,
    kind: ZoneKind,
    player: Option<PlayerId>,
) -> Option<ObjectLocation> {
    active_context(state).location(kind, player)
}

pub(in crate::game) fn objects_in(
    state: &crate::state::MagicState,
    location: ObjectLocation,
) -> &[ObjectId] {
    active_context(state)
        .objects_in(location)
        .expect("region and container invariant")
}

pub(in crate::game) fn owner(
    state: &crate::state::MagicState,
    object: ObjectId,
) -> Option<PlayerId> {
    let object = state.objects().get(object)?;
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
