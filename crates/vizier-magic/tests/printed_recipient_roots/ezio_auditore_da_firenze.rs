#![forbid(clippy::wildcard_enum_match_arm)]

use crate::combat_cost_grant::{
    A, B, MOUNTAIN, SWAMP, audit, hit, puzzle, replay_cast, unavailable,
};
use crate::{common, knight};
use vizier_magic_wire::state::{MatchStatus, WinLossDraw};

const SOURCE: &str = include_str!("ezio_auditore_da_firenze.jsonl");
const EZIO: &str = "3017ac79-37f1-4cc1-8efd-4add027618a2";
const ASSASSIN: &str = "9ed6f28f-a3db-48c5-9ab0-b90a7fba5f57";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

#[test]
fn freerunning_grant_offers_two_black_only_after_an_assassin_hit() {
    let mut game = puzzle(SOURCE, &[EZIO, SWAMP, SWAMP], ASSASSIN, 20);
    let mut id = 1;
    unavailable(&game, ASSASSIN);
    hit(&mut game, &mut id, EZIO);
    assert!(game.pending_payment().is_none());
    replay_cast(&mut game, &mut id, ASSASSIN, 702_173);
}

#[test]
fn conditional_five_color_payment_queues_a_separate_loss_for_the_damaged_player() {
    let colors = [EZIO, PLAINS, ISLAND, SWAMP, MOUNTAIN, FOREST];
    let mut above = puzzle(SOURCE, &colors, ASSASSIN, 14);
    hit(&mut above, &mut 1, EZIO);
    assert!(above.pending_payment().is_none());
    assert_eq!(
        above
            .state()
            .active_instance()
            .players
            .get(&B)
            .unwrap()
            .life
            .get(),
        11
    );
    audit(&above, "above ten life");

    let mut game = puzzle(SOURCE, &colors, ASSASSIN, 13);
    hit(&mut game, &mut 1, EZIO);
    let payment = game.pending_payment().expect("payable at ten");
    assert_eq!(payment.player, A);
    audit(&game, "payment during resolution");
    let id = game.pending_command_id().unwrap();
    common::issued_payment(&mut game, &payment, id);
    assert!(matches!(game.state().status(), MatchStatus::InProgress));
    for viewer in [A, B] {
        let mut root = knight::root_with_graph(&game, viewer, |graph| {
            assert_eq!(graph.stack.len(), 1);
        })
        .unwrap();
        knight::resolve(&mut root, &mut 80);
        let MatchStatus::Ended { outcomes, .. } = root.state().status() else {
            panic!("reflexive trigger did not resolve");
        };
        assert!(
            outcomes
                .iter()
                .any(|row| row.player == B && row.result == WinLossDraw::Loss)
        );
    }
    knight::resolve(&mut game, &mut (id.0 + 1));
    assert!(matches!(game.state().status(), MatchStatus::Ended { .. }));
}
