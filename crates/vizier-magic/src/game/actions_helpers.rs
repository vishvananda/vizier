#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;

pub(crate) fn target_reference(target: Target) -> crate::state::TargetRef {
    match target {
        Target::Player(player) => crate::state::TargetRef::Player(player),
        Target::Object(object) => crate::state::TargetRef::Object(object),
    }
}

pub(crate) fn target_groups_have_completion(groups: &[PendingTargetGroup]) -> bool {
    different_targets_exist(groups, &mut Vec::new())
        && groups.iter().all(|group| {
            group.minimum == 0
                || (!group.legal_targets.is_empty()
                    && (group.allow_repeated
                        || usize::try_from(group.minimum)
                            .is_ok_and(|minimum| minimum <= group.legal_targets.len())))
        })
}

/// Whether each required group that must differ from an earlier group can
/// still take a target of its own. The groups that have such a relation hold
/// one target each, one for each chosen mode, so the search is over a few.
fn different_targets_exist(
    groups: &[PendingTargetGroup],
    chosen: &mut Vec<(u32, super::Target)>,
) -> bool {
    use vizier_engine::target_relation::TargetGroupRule;
    let linked = |group: &PendingTargetGroup| {
        groups.iter().any(|other| {
            other
                .relations
                .iter()
                .chain(&group.relations)
                .any(|relation| {
                    matches!(relation.rule, TargetGroupRule::OtherThanGroup(id)
                    if id == group.id || id == other.id)
                })
        })
    };
    let Some(next) = groups.iter().find(|group| {
        group.minimum == 1 && linked(group) && !chosen.iter().any(|(id, _)| *id == group.id)
    }) else {
        return true;
    };
    let others = next
        .relations
        .iter()
        .filter_map(|relation| {
            if let TargetGroupRule::OtherThanGroup(id) = relation.rule {
                Some(id)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    next.legal_targets.iter().any(|target| {
        if chosen
            .iter()
            .any(|(id, taken)| others.contains(id) && taken == target)
        {
            return false;
        }
        chosen.push((next.id, *target));
        let found = different_targets_exist(groups, chosen);
        chosen.pop();
        found
    })
}

pub(crate) fn permanent(
    player: PlayerId,
    timestamp: crate::state::Timestamp,
    tapped: bool,
) -> ObjectRole {
    ObjectRole::Permanent(PermanentState {
        base_controller: player,
        controlled_since: timestamp,
        tapped,
        tap_state_epoch: timestamp,
        phased_out: false,
        damage: crate::state::DamageState {
            marked: CheckedI64::ZERO,
            deathtouch_sources: Vec::new(),
            last_marked_at: None,
        },
        battlefield_timestamp: timestamp,
        last_declared_attacker_turn: None,
    })
}
