//! Magic binds each expanded occurrence to its defending opponent's identity.
use super::query::RulesQuery;
use super::{PendingTargetGroup, Target};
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
    if definition.chooser != TargetChooser::AbilityControllerForEachOpponent {
        return groups;
    }
    let [group] = groups.as_slice() else {
        return groups;
    };
    query.participating_players().into_iter().filter(|player| query.players_are_opponents(controller, *player))
        .filter_map(|player| {
            let id = vizier_content_magic::opponent_target_groups::player_group(player)?;
            let mut group = group.clone();
            group.id = id;
            group.legal_targets.retain(|target| matches!(target, Target::Object(object) if query.controller(*object) == Some(player)));
            Some(group)
        }).collect()
}

pub(super) fn legal(query: RulesQuery<'_>, id: u32, target: &crate::state::TargetRef) -> bool {
    vizier_content_magic::opponent_target_groups::group_player(id).is_none_or(|player| {
        matches!(target, crate::state::TargetRef::Object(object) if query.controller(*object) == Some(player))
    })
}
