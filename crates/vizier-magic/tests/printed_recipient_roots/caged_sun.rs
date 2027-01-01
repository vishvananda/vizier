#[test]
fn recorded_color_rewards_only_its_controller() {
    crate::chosen_mana::exercise(
        include_str!("caged-sun.jsonl"),
        "09b895ff-e729-48d1-bfc1-ea5fd7adda6a",
        6,
        2,
        1,
    );
}
