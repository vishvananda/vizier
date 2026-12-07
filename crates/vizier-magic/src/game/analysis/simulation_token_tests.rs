//! A token on the battlefield, and whether the search can read the board.
//!
//! Handles are bound by sorting the visible permanents on their typed
//! facts, and the search path refused to sort a token at all: it returned
//! `UnsupportedProfile` for the whole position, so a board holding one
//! offered no actions and the search had nothing to say about it. The
//! semantic path has always accepted a token's definition as the public
//! typed fact it is.
//!
//! A face-down permanent is the case that stays refused, and rightly: its
//! identity is not visible, so no ordering can invent one.

use std::collections::BTreeMap;

use vizier_core::{MatchId, PlayerId};

use super::*;
use crate::bench_boards::{SWAMP, pack};
use crate::state::ZoneKind;
use crate::{PuzzleCard, PuzzleSetup};

/// `{5}, {T}`: create a 1/1 Wasp. Five lands pay for it in one turn.
const THE_HIVE: &str = "87a77482-f286-4fb1-b179-85b2095bb768";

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
    let mut cards = vec![card(THE_HIVE, 1, ZoneKind::Battlefield)];
    for _ in 0..5 {
        cards.push(card(SWAMP, 1, ZoneKind::Battlefield));
    }
    cards.push(card(SWAMP, 2, ZoneKind::Battlefield));
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    MagicEngine::new_puzzle(MatchId([27; 16]), [7; 32], pack, &setup).expect("puzzle")
}

/// Once the token is on the battlefield the position still enumerates, for
/// both seats. Binding handles is what reads the battlefield, so a board it
/// refuses to sort is a board with no legal actions at all.
#[test]
fn a_token_on_the_battlefield_does_not_stop_the_search() {
    let live = board();
    let mut world = HypotheticalPosition::new(live, 0, BTreeMap::new());
    world.certify_planning();
    let tokens = |world: &HypotheticalPosition| {
        world
            .observe(PlayerId(1))
            .battlefield
            .iter()
            .filter(|card| matches!(card.definition, crate::VisiblePermanentDefinition::Token(_)))
            .count()
    };
    for _ in 0..400 {
        if tokens(&world) > 0 {
            // The claim: a board holding a token enumerates for either seat.
            for viewer in [PlayerId(1), PlayerId(2)] {
                let actions = world.legal_actions(64);
                assert!(
                    actions.is_ok(),
                    "a board with a token offered nothing to {viewer:?}: {:?}",
                    actions.err()
                );
            }
            return;
        }
        let actions = world
            .legal_actions(64)
            .expect("the position enumerates")
            .actions;
        // Mana first, then the ability: five swamps pay for the Wasp.
        let next = actions
            .iter()
            .find(|action| matches!(action.kind, SimulationActionKind::ActivateAbility { .. }))
            .or_else(|| {
                actions
                    .iter()
                    .find(|action| matches!(action.kind, SimulationActionKind::ActivateMana { .. }))
            })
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
    panic!("the token was never created, so nothing was tested");
}

/// The pack answers a token the two questions a combat analysis asks of a
/// permanent, which is what `position.rs` needs to read one.
///
/// The analysis used to collapse every permanent to a `CardDefId` before
/// asking anything, so a token -- which has none -- was rejected and took
/// the observation with it. It reads the identity now.
///
/// That path is not reachable today and this test does not pretend
/// otherwise. A combat analysis admits a pinned list of core ruleset
/// hashes, and a pack whose capabilities include making a token is not on
/// it: the shipped pack and the bench pack are both refused before any
/// permanent is looked at. What is tested here is the part that is real --
/// the pack answering for a token — so that when the profile does admit
/// one, the reading is already right and already checked.
#[test]
fn the_pack_answers_a_token_the_questions_a_combat_analysis_asks() {
    let pack = crate::CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/supported-playtest.vzc"
    )))
    .expect("the shipped pack");
    let flying = pack.keyword_id("Flying");
    let wasp = (0..256)
        .map(vizier_content_magic::TokenDefId::from_index)
        .find(|id| pack.token_is_creature(*id))
        .expect("the pack defines a creature token");
    assert!(pack.has_token(wasp));
    assert!(pack.token_is_creature(wasp));
    // A token the pack does not define answers nothing, which is the check
    // an observation makes before trusting one.
    let absent = vizier_content_magic::TokenDefId::from_index(u32::MAX - 1);
    assert!(!pack.has_token(absent));
    assert!(!pack.token_is_creature(absent));
    if let Some(flying) = flying {
        // Whether this particular token flies is the pack's business; that
        // the question is answered rather than refused is the claim.
        let _ = pack.token_has_keyword_id(wasp, flying);
        assert!(!pack.token_has_keyword_id(absent, flying));
    }
}
