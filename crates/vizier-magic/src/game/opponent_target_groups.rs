//! Magic binds each expanded occurrence to the identity of its player: the
//! controller of a permanent, or the owner of a card in another zone.
use super::query::RulesQuery;
use super::{PendingTargetGroup, Target};
use crate::state::ObjectRole;
use vizier_content_magic::opponent_target_groups::per_player;
use vizier_content_magic::{TargetChooser, TargetGroupDefinition};
use vizier_core::PlayerId;

pub(super) fn expand(
    query: RulesQuery<'_>,
    definitions: &[&TargetGroupDefinition],
    controller: PlayerId,
    groups: Vec<PendingTargetGroup>,
) -> Vec<PendingTargetGroup> {
    let [definition] = definitions else {
        return groups;
    };
    if !per_player(definition.chooser) {
        return groups;
    }
    let [group] = groups.as_slice() else {
        return groups;
    };
    let each = definition.chooser == TargetChooser::AbilityControllerForEachPlayer;
    query
        .participating_players()
        .into_iter()
        .filter(|player| each || query.players_are_opponents(controller, *player))
        .filter_map(|player| {
            let id = vizier_content_magic::opponent_target_groups::player_group(player)?;
            let mut group = group.clone();
            group.id = id;
            group.legal_targets.retain(|target| {
                matches!(target, Target::Object(object) if side(query, *object) == Some(player))
            });
            // A player with nothing to choose states no requirement.
            let found = u32::try_from(group.legal_targets.len()).unwrap_or(u32::MAX);
            group.minimum = group.minimum.min(found);
            Some(group)
        })
        .collect()
}

/// The player whose group an object can be chosen for.
fn side(query: RulesQuery<'_>, object: vizier_core::ObjectId) -> Option<PlayerId> {
    let permanent = query
        .object(object)
        .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)));
    if permanent {
        query.controller(object)
    } else {
        query.owner(object)
    }
}

pub(super) fn legal(query: RulesQuery<'_>, id: u32, target: &crate::state::TargetRef) -> bool {
    vizier_content_magic::opponent_target_groups::group_player(id).is_none_or(|player| {
        matches!(target, crate::state::TargetRef::Object(object) if side(query, *object) == Some(player))
    })
}
