use crate::attacking_chosen_player::prove;

#[test]
fn flying_and_attacker_power_survive_recipient_reconstruction() {
    prove(
        include_str!("beckoning_will_o_wisp.jsonl"),
        "d39df714-bd0b-4de8-b9df-55713bab7f35",
        3,
        false,
        true,
    );
}
