//! A spent Treasure, including a sacrificed token, qualifies the first cast.
use crate::first_cast::{A, B, answer, cast, main_phase, prompt, resolve, setup, shared};
use crate::knight::{object_in, root, root_with_graph};
use vizier_magic_wire::MagicEngine;
use vizier_magic_wire::state::{HistoryFactKind, ZoneKind};

const RAIN: &str = "ef1e2d3d-e977-4729-9430-eba6242e5dfe";
const MACHETE: &str = "394fae8f-3757-4e08-b97c-5d7c451f4e72";
const SPLITTER: &str = "452e3f5f-ce17-4682-966b-5cc100210aee";
const ELVES: &str = "68954295-54e3-4303-a6bc-fc4547a4e3a3";
const HIT: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

fn waiting() -> MagicEngine {
    let (mut game, mut id) = setup(
        include_str!("rain_of_riches.jsonl"),
        &[
            ("Rain of Riches", A, ZoneKind::Hand, 1),
            ("Mountain", A, ZoneKind::Battlefield, 5),
            ("Trusty Machete", A, ZoneKind::Hand, 1),
            ("Bonesplitter", A, ZoneKind::Hand, 1),
            ("Llanowar Elves", A, ZoneKind::Hand, 1),
            ("Memnite", A, ZoneKind::Library, 4),
            ("Mountain", B, ZoneKind::Library, 3),
        ],
    );
    for viewer in [A, B] {
        assert_eq!(
            shared(&root(&game, viewer).unwrap(), ZoneKind::Battlefield).len(),
            5
        );
    }
    cast(&mut game, &mut id, ZoneKind::Hand, RAIN);
    resolve(&mut game, &mut id);
    assert_eq!(shared(&game, ZoneKind::Stack).len(), 1);
    resolve(&mut game, &mut id);
    assert_eq!(shared(&game, ZoneKind::Battlefield).len(), 8);
    cast(&mut game, &mut id, ZoneKind::Hand, MACHETE);
    assert_eq!(shared(&game, ZoneKind::Battlefield).len(), 7);
    assert_eq!(shared(&game, ZoneKind::Stack).len(), 2);
    prompt(&mut game, &mut id);
    game
}

#[test]
fn cascade_both_roots_preserve_paid_cast_after_sacrifice_and_resolution() {
    let live = waiting();
    for viewer in [A, B] {
        let mut game = root(&live, viewer).unwrap();
        let mut id = answer(&mut game, true);
        assert_eq!(shared(&game, ZoneKind::Stack).len(), 2);
        resolve(&mut game, &mut id);
        object_in(&game, None, ZoneKind::Battlefield, HIT);
        assert_eq!(shared(&game, ZoneKind::Stack).len(), 1);
        resolve(&mut game, &mut id);
        object_in(&game, None, ZoneKind::Battlefield, MACHETE);
        let mut resumed = root(&game, viewer).unwrap();
        let mut serial = 50;
        cast(&mut resumed, &mut serial, ZoneKind::Hand, SPLITTER);
        assert_eq!(shared(&resumed, ZoneKind::Stack).len(), 1);
        resolve(&mut resumed, &mut serial);
        object_in(&resumed, None, ZoneKind::Battlefield, SPLITTER);
    }
}

#[test]
fn declined_cascade_consumes_the_occurrence_until_next_turn() {
    let live = waiting();
    for viewer in [A, B] {
        let mut game = root(&live, viewer).unwrap();
        let mut id = answer(&mut game, false);
        assert_eq!(shared(&game, ZoneKind::Stack).len(), 1);
        assert!(shared(&game, ZoneKind::Exile).is_empty());
        resolve(&mut game, &mut id);
        main_phase(&mut game, &mut id, B);
        main_phase(&mut game, &mut id, A);
        // Only the second Treasure can supply green.
        cast(&mut game, &mut id, ZoneKind::Hand, ELVES);
        assert_eq!(shared(&game, ZoneKind::Stack).len(), 2);
        prompt(&mut game, &mut id);
        answer(&mut game, true);
        assert_eq!(shared(&game, ZoneKind::Stack).len(), 2);
    }
}

#[test]
fn cascade_roots_reject_payment_on_a_noncast_move() {
    let game = waiting();
    for viewer in [A, B] {
        assert!(
            root_with_graph(&game, viewer, |graph| {
                let forged = graph
                    .rules_history
                    .iter_mut()
                    .find_map(|fact| {
                        let HistoryFactKind::Moved { change, .. } = &mut fact.kind else {
                            return None;
                        };
                        change.sacrificed.then_some(change)
                    })
                    .expect("sacrificed Treasure");
                std::sync::Arc::make_mut(forged).treasure_mana = true;
            })
            .is_err()
        );
    }
}
