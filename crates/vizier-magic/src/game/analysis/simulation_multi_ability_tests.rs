//! An activated ability from a card that has more than one.
//!
//! The projection used to match a stack ability's source with
//! `let [ability] = abilities.as_slice()`, so the card it came from had to
//! have exactly one ability or the position would not project and the search
//! returned `UnsupportedProfile` for all of it. Most of the eight Revised
//! recipes are single-ability cards and never showed it; twenty-five cards
//! in the Unlimited fixture alone have several, including Pestilence, Rock
//! Hydra, Mana Vault and every dual land.
//!
//! The announcement records which ability it is, so nothing has to be
//! inferred from how many the card happens to print.

use std::collections::BTreeMap;

use vizier_core::{MatchId, PlayerId};

use super::*;
use crate::bench_boards::pack;
use crate::state::ZoneKind;
use crate::{PuzzleCard, PuzzleSetup};

/// Pestilence: an upkeep trigger and `{B}`: damage to everything. Two
/// abilities, one of them activated, and the swamps to pay for it.
const PESTILENCE: &str = "dafe63ef-f3d6-45e7-877a-573da92ba85e";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn board() -> MagicEngine {
    let pack = pack();
    let card = |oracle: &str, owner: u32, zone: ZoneKind| PuzzleCard {
        definition: pack.id_for_oracle(oracle).expect("card"),
        owner: PlayerId(owner),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![
            card(PESTILENCE, 1, ZoneKind::Battlefield),
            card(SWAMP, 1, ZoneKind::Battlefield),
            card(SWAMP, 1, ZoneKind::Battlefield),
            card(SWAMP, 2, ZoneKind::Battlefield),
        ],
    };
    MagicEngine::new_puzzle(MatchId([23; 16]), [6; 32], pack, &setup).expect("puzzle")
}

/// With the ability on the stack, the hidden-information export still
/// describes it.
///
/// That export is the recipient search's whole view of a position, so a
/// refusal here is not a missing detail: the position cannot be searched at
/// all. The omniscient path the learning harness uses does not read this
/// code, which is why the roster never tripped it and why it needs a test
/// of its own.
#[test]
fn an_ability_from_a_card_with_several_still_exports() {
    let live = board();
    let mut world = HypotheticalPosition::new(live, 0, BTreeMap::new());
    world.certify_planning();
    for _ in 0..200 {
        let actions = world
            .legal_actions(64)
            .expect("the position enumerates")
            .actions;
        let activate = actions
            .iter()
            .find(|action| matches!(action.kind, SimulationActionKind::ActivateAbility { .. }));
        if let Some(activate) = activate {
            let mut after = apply(&world, &activate.clone());
            for _ in 0..8 {
                if after.stack_size() > 0 {
                    for viewer in [PlayerId(1), PlayerId(2)] {
                        let exported = after.engine().observe_for_simulation(viewer);
                        assert!(
                            exported.is_ok(),
                            "{viewer:?} could not export a stack holding the ability: {:?}",
                            exported.err()
                        );
                    }
                    return;
                }
                let next = after
                    .legal_actions(64)
                    .expect("enumerates")
                    .actions
                    .first()
                    .cloned();
                let Some(next) = next else { break };
                after = apply(&after, &next);
            }
            panic!("the ability never sat on the stack, so nothing was exported");
        }
        // Mana first: the ability costs {B}, so a swamp has to be tapped
        // before it is ever offered, and passing would walk the turn past it.
        let next = actions
            .iter()
            .find(|action| matches!(action.kind, SimulationActionKind::ActivateMana { .. }))
            .or_else(|| {
                actions
                    .iter()
                    .find(|action| action.kind == SimulationActionKind::Pass)
            })
            .or_else(|| actions.first())
            .expect("an action")
            .clone();
        world = apply(&world, &next);
    }
    panic!("the ability was never activated, so nothing was tested");
}
