use crate::knight::{object_in, root};
use crate::paired_entry_colors::{A, B, BIRD, cast_bird, check, enter, resolve};
use vizier_magic_wire::state::ZoneKind;

#[test]
fn tablet_rechecks_the_observed_spell_against_the_entry_pair() {
    const SOURCE: &str = include_str!("tablet_of_the_guilds.jsonl");
    const TABLET: &str = "71ce7034-1400-4e7c-9ef3-37baed669faf";
    for (pair, gain) in [([1, 2], 2), ([4, 2], 1), ([5, 3], 0)] {
        let entered = enter(SOURCE, TABLET, 2, 2, pair);
        for viewer in [A, B] {
            let mut game = root(&entered, viewer).expect("chosen colors at priority");
            let mut id = 100;
            cast_bird(&mut game, &mut id);
            check(&game, if gain == 0 { 1 } else { 2 }, 20);
            if gain > 0 {
                resolve(&mut game, &mut id);
                check(&game, 1, 20 + gain);
            }
            resolve(&mut game, &mut id);
            object_in(&game, None, ZoneKind::Battlefield, BIRD);
            check(&game, 0, 20 + gain);
        }
    }
}
