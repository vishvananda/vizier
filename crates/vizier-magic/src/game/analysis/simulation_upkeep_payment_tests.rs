//! Optional upkeep payments, and whether the search can read the positions
//! around them.
//!
//! Paralyze and Brass Man both offer "you may pay; if you do, untap" at the
//! upkeep. A Shandalar capture stopped with `NoLegalActions` at an upkeep in
//! a game with Brass Man, and a special action with no simulation action to
//! carry it looked like the cause. These show it is not: both payments are an
//! ordinary payment flow the search enumerates, pay or cancel, and the search
//! has something to do at every position through the upkeep. They stay as
//! coverage of those positions; the fault is being reproduced from its own
//! game.

use std::collections::BTreeMap;

use vizier_core::{MatchId, PlayerId};

use super::*;
use crate::bench_boards::{FOREST, pack};
use crate::state::ZoneKind;
use crate::{PuzzleCard, PuzzleSetup};

const PARALYZE: &str = "e9b4e857-39e5-4a06-89ad-3dd94b3f252a";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BRASS_MAN: &str = "64f56228-7874-4465-ba58-1049083ea02f";

fn supported() -> crate::CardPack {
    crate::CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/supported-playtest.vzc"
    )))
    .expect("the shipped pack")
}

/// Player two's permanent that pays at upkeep to untap, tapped, with four
/// forests to pay for it, and player one to move. `aura` puts `upkeep` on a
/// Grizzly Bears; otherwise `upkeep` is the tapped permanent itself.
fn board(pack: crate::CardPack, upkeep: &str, aura: bool) -> MagicEngine {
    let card = |oracle: &str, owner: u32, tapped: bool, attached_to: Option<usize>| PuzzleCard {
        definition: pack.id_for_oracle(oracle).expect("card"),
        owner: PlayerId(owner),
        zone: ZoneKind::Battlefield,
        tapped,
        plus_one_counters: 0,
        attached_to,
    };
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![
            if aura {
                card(BEARS, 2, true, None)
            } else {
                card(upkeep, 2, true, None)
            },
            if aura {
                card(upkeep, 1, false, Some(0))
            } else {
                card(FOREST, 1, false, None)
            },
            card(FOREST, 2, false, None),
            card(FOREST, 2, false, None),
            card(FOREST, 2, false, None),
            card(FOREST, 2, false, None),
            card(FOREST, 1, false, None),
        ]
        .into_iter()
        // Libraries, or the first draw ends the game.
        .chain((0..10).flat_map(|_| {
            [1, 2].map(|owner| PuzzleCard {
                definition: pack.id_for_oracle(FOREST).expect("card"),
                owner: PlayerId(owner),
                zone: ZoneKind::Library,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
        }))
        .collect(),
    };
    MagicEngine::new_puzzle(MatchId([31; 16]), [3; 32], pack, &setup).expect("puzzle")
}

/// Every position through player two's upkeep offers the search something
/// to do, including the one where the payment is on offer.
#[test]
fn an_optional_upkeep_payment_leaves_the_search_something_to_do() {
    walk_through_upkeep(board(pack(), PARALYZE, true));
}

/// Brass Man: "At the beginning of your upkeep, you may pay {1}. If you do,
/// untap this creature." Only the shipped pack defines it.
#[test]
fn brass_mans_upkeep_payment_leaves_the_search_something_to_do() {
    walk_through_upkeep(board(supported(), BRASS_MAN, false));
}

fn walk_through_upkeep(live: MagicEngine) {
    let mut world = HypotheticalPosition::new(live, 0, BTreeMap::new());
    world.certify_planning();
    let mut reached_upkeep = false;
    for _ in 0..120 {
        let view = world.observe(PlayerId(1));
        assert!(view.terminal.is_none(), "the game ended before the upkeep");
        let turn = view.turn;
        if turn.active_player == Some(PlayerId(2))
            && turn.step == Some(crate::state::StepKind::Upkeep)
        {
            reached_upkeep = true;
        }
        let actions = world.legal_actions(64);
        let actions = match actions {
            Ok(actions) => actions.actions,
            Err(error) => panic!("the search could not read the position: {error:?} at {turn:?}"),
        };
        assert!(
            !actions.is_empty(),
            "no legal action for the search at {turn:?}"
        );
        if reached_upkeep && turn.step != Some(crate::state::StepKind::Upkeep) {
            return;
        }
        let quiet = actions
            .iter()
            .find(|action| action.kind == SimulationActionKind::Pass)
            .or_else(|| actions.first())
            .expect("an action")
            .clone();
        world = apply(&world, &quiet);
    }
    assert!(reached_upkeep, "the walk never reached player two's upkeep");
}
