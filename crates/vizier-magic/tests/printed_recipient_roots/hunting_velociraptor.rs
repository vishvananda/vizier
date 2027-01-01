#![forbid(clippy::wildcard_enum_match_arm)]

use crate::combat_cost_grant::{B, BEAR, MOUNTAIN, audit, hit, puzzle, replay_cast, unavailable};

const SOURCE: &str = include_str!("hunting_velociraptor.jsonl");
const RAPTOR: &str = "bca33fb6-cd37-4259-8c0b-7a4675754a00";
const DREADMAW: &str = "08c7db90-c0cf-4482-b7ee-bb033e5996d2";
const REGISAUR: &str = "acdbaa99-18c9-4aa1-8797-69837ca7d8f5";
const CORPSE: &str = "fea95888-e16a-4209-9cd4-623f7f4d2f67";

#[test]
fn prowl_grant_uses_the_damaging_creatures_types_and_the_announced_spell() {
    for (attacker, spell, damage) in [(RAPTOR, DREADMAW, 3), (CORPSE, REGISAUR, 2)] {
        let mut game = puzzle(
            SOURCE,
            &[RAPTOR, CORPSE, MOUNTAIN, MOUNTAIN, MOUNTAIN],
            spell,
            20,
        );
        let mut id = 1;
        unavailable(&game, spell);
        hit(&mut game, &mut id, attacker);
        assert_eq!(
            game.state()
                .active_instance()
                .players
                .get(&B)
                .unwrap()
                .life
                .get(),
            20 - damage
        );
        replay_cast(&mut game, &mut id, spell, 702_076);
    }
}

#[test]
fn prowl_grant_does_not_read_damage_by_an_unrelated_type() {
    let mut game = puzzle(
        SOURCE,
        &[RAPTOR, BEAR, MOUNTAIN, MOUNTAIN, MOUNTAIN],
        DREADMAW,
        20,
    );
    hit(&mut game, &mut 1, BEAR);
    audit(&game, "no shared creature type");
    unavailable(&game, DREADMAW);
}
