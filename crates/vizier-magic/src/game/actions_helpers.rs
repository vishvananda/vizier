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
    groups.iter().all(|group| {
        group.minimum == 0
            || (!group.legal_targets.is_empty()
                && (group.allow_repeated
                    || usize::try_from(group.minimum)
                        .is_ok_and(|minimum| minimum <= group.legal_targets.len())))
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
