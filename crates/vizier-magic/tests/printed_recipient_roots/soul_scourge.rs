#[test]
fn remembered_player_survives_departure_in_both_roots() {
    crate::remembered_player::prove(
        include_str!("soul-scourge.jsonl"),
        "d66e89a3-d582-4867-899c-f560b8a5b973",
        5,
        3,
    );
}
