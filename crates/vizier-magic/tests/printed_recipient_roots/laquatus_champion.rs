#[test]
fn remembered_player_survives_departure_in_both_roots() {
    crate::remembered_player::prove(
        include_str!("laquatus-champion.jsonl"),
        "693ddb18-00d2-4784-90a0-701a64195034",
        6,
        6,
    );
}
