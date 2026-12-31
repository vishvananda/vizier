//! Check the continued mana choices and counters in each independent root.
use crate::knight::root;
use crate::old_growth_troll::{A, B, keyword, pair, produce, returned};
use vizier_magic_wire::MagicEngine;
use vizier_magic_wire::state::ManaKind;

const SOURCE: &str = include_str!("harold_and_bob.jsonl");
const HAROLD: &str = "d0ecea04-9768-4b09-8718-dd59135251e3";

fn counters(game: &MagicEngine, expected: i64) {
    let players = &game.state().active_instance().players;
    let rad = vizier_magic_wire::counter_kind_id(vizier_content_magic::CounterKind::Rad);
    assert_eq!(
        players[&A]
            .counters
            .get(&rad)
            .map_or(0, |value| value.get()),
        expected
    );
    assert!(players[&B].counters.is_empty());
}

#[test]
fn returned_aura_replaces_keywords_and_grants_one_color_with_radiation() {
    use ManaKind::{Black, Blue, Green, Red, White};
    let game = returned(SOURCE, HAROLD, &["Reach", "Vigilance"]);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        let (aura, land) = pair(&copy, HAROLD);
        assert!(!keyword(&copy, aura, "Reach"));
        assert!(!keyword(&copy, aura, "Vigilance"));
        let ordinal = copy
            .effective_granted_activation_ordinal(land, aura, 1)
            .unwrap();
        assert_ne!(ordinal, 0);
        assert_eq!(
            copy.effective_granted_activation_ordinal(land, aura, 2),
            None
        );
        let mut ordinary = copy.clone();
        produce(&mut ordinary, land, 0, None, Green, 1);
        counters(&ordinary, 0);
        for color in [White, Blue, Black, Red, Green] {
            let mut granted = copy.clone();
            produce(&mut granted, land, ordinal, Some(color), color, 3);
            counters(&granted, 2);
            for observer in [A, B] {
                let after = root(&granted, observer).unwrap();
                counters(&after, 2);
                let pool = &after.state().active_instance().players[&A].mana;
                assert_eq!(pool.len(), 1);
                assert_eq!((pool[0].kind, pool[0].amount.get()), (color, 3));
            }
        }
    }
}
