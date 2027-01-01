use crate::attacking_chosen_player::prove;

#[test]
fn menace_tracks_the_current_player_defender() {
    prove(
        include_str!("triarch_stalker.jsonl"),
        "1b3ae9c3-1940-4fb8-a47c-2d9e1790f4a3",
        2,
        true,
        false,
    );
}
