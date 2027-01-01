#[test]
fn recorded_color_rewards_either_basic_land_controller() {
    crate::chosen_mana::exercise(
        include_str!("gauntlet-of-power.jsonl"),
        "1182591d-8660-4a2e-8d77-2fc544b02b66",
        5,
        3,
        2,
    );
}
