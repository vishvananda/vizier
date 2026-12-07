use crate::state::DefenderRef;
use vizier_core::PlayerId;

pub(super) fn defender_is_owner_or_controlled_permanent<R>(
    defender: &DefenderRef<R>,
    owner: PlayerId,
    permanent_controller: impl FnOnce(&R) -> Option<PlayerId>,
) -> bool {
    match defender {
        DefenderRef::Player(player) => *player == owner,
        DefenderRef::Planeswalker(permanent) | DefenderRef::Battle(permanent) => {
            permanent_controller(permanent) == Some(owner)
        }
    }
}

#[cfg(test)]
pub(crate) fn block_exception_matches_owner_player_and_current_permanent_controller() {
    use crate::state::ObjectReference;

    let owner = PlayerId(1);
    let other = PlayerId(2);
    let player_defender: DefenderRef<ObjectReference> = DefenderRef::Player(owner);
    assert!(defender_is_owner_or_controlled_permanent(
        &player_defender,
        owner,
        |_| None
    ));
    assert!(!defender_is_owner_or_controlled_permanent(
        &DefenderRef::<ObjectReference>::Player(other),
        owner,
        |_| None
    ));

    let permanent = ObjectReference::Live(vizier_core::ObjectId::from_parts(1, 1));
    assert!(defender_is_owner_or_controlled_permanent(
        &DefenderRef::Planeswalker(permanent.clone()),
        owner,
        |_| Some(owner)
    ));
    assert!(!defender_is_owner_or_controlled_permanent(
        &DefenderRef::Battle(permanent),
        owner,
        |_| Some(other)
    ));
}
