use crate::knight::{object_in, root};
use crate::paired_entry_colors::{A, B, BIRD, cast_bird, check, enter, resolve};
use vizier_magic_wire::state::ZoneKind;

#[test]
fn seal_locks_the_discount_for_each_matching_chosen_color() {
    const SOURCE: &str = include_str!("seal_of_the_guildpact.jsonl");
    const SEAL: &str = "9a2d60bc-3024-4a1b-ad74-81645fd227c4";
    for (pair, generic) in [([2, 1], 0), ([3, 1], 1), ([4, 5], 2)] {
        let entered = enter(SOURCE, SEAL, 5, generic, pair);
        for viewer in [A, B] {
            let mut game = root(&entered, viewer).expect("chosen colors at priority");
            let mut id = 100;
            cast_bird(&mut game, &mut id);
            check(&game, 1, 20);
            resolve(&mut game, &mut id);
            object_in(&game, None, ZoneKind::Battlefield, BIRD);
            check(&game, 0, 20);
        }
    }
}
