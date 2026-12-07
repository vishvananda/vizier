use super::*;

pub(super) fn combat_player_attack_history_round_trips_and_changes_hash() {
    let mut state = state_with_complete_combat();
    let before = state.canonical_hash();
    let address = *state.scheduler.runnable.front().unwrap();
    state
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .combat
        .as_mut()
        .unwrap()
        .player_attacks
        .insert((PlayerId(1), PlayerId(2)));
    assert_ne!(state.canonical_hash(), before);
    let restored = round_trip(&state);
    assert_eq!(restored, state);
    assert_eq!(restored.canonical_hash(), state.canonical_hash());
}
