use crate::multikicker_targets::{BEAR, CRAB, THOPTER, permanent, prove};
use vizier_magic_wire::Target;

#[test]
fn strength_announces_two_kicks_and_puts_one_counter_on_each_creature() {
    prove(
        include_str!("strength_of_the_tajuru.jsonl"),
        "132401fb-6754-4190-9c85-1e57e7f63ed6",
        "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6",
        |game| {
            let creature = |oracle| Target::Object(permanent(game, oracle));
            vec![
                vec![creature(BEAR)],
                vec![creature(CRAB), creature(THOPTER)],
            ]
        },
        |game| {
            for (oracle, power) in [(BEAR, 3), (CRAB, 2), (THOPTER, 1)] {
                let stats = game
                    .current_characteristics(permanent(game, oracle))
                    .unwrap();
                assert_eq!(stats.power.unwrap().get(), power);
            }
        },
    );
}
