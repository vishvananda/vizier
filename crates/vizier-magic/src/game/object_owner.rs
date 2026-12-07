use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, query::RulesQuery};
use crate::state::{ComponentOwner, MagicEventKind, MagicState, TargetRef};

pub(super) fn change<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
    owner: PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let TargetRef::Object(object) = target else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    engine
        .into()
        .object_owner_mutations(*object, owner)
        .ok_or(EngineFault::InvalidResolutionEffect)
}

pub(super) fn mutations(
    state: &MagicState,
    object: ObjectId,
    owner: PlayerId,
) -> Option<Vec<MagicEventKind>> {
    let components = state
        .objects()
        .get(object)?
        .representation
        .card_like()?
        .components();
    if components.is_empty() {
        return None;
    }
    let after = ComponentOwner::Player(owner);
    components
        .iter()
        .map(|component| {
            let before = state.components.get(*component)?.owner;
            Some((*component, before))
        })
        .collect::<Option<Vec<_>>>()
        .map(|components| {
            components
                .into_iter()
                .filter_map(|(component, before)| {
                    (before != after).then_some(MagicEventKind::ComponentOwnerChanged {
                        component,
                        before,
                        after,
                    })
                })
                .collect()
        })
}
