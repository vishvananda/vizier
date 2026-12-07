//! A creature that must attack, and what the search may offer for it.
//!
//! The action enumeration used to refuse a declaration offer outright when
//! any attacker was required, so a board holding one produced no legal
//! actions at all and the search returned `UnsupportedProfile` for the whole
//! position. The Shandalar roster reaches this constantly -- Juggernaut
//! prints it and Siren's Call grants it to everything the active player
//! controls -- and the eight Revised recipes never did.
//!
//! The rules half of this is already covered: `03-combat`'s
//! `attacks-each-combat-rejects-omission` says production refuses a
//! declaration that leaves a required attacker out. What was missing is that
//! the search never offered one to refuse.

use std::collections::BTreeMap;

use vizier_core::{MatchId, PlayerId};

use super::*;
use crate::bench_boards::{JUGGERNAUT, MOUNTAIN, PLAINS, SAVANNAH_LIONS, pack};
use crate::state::ZoneKind;
use crate::{PuzzleCard, PuzzleSetup};

/// Player one with a Juggernaut and a Savannah Lions, at the point of
/// declaring attackers. The Lions is the free choice; the Juggernaut is not.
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
            card(JUGGERNAUT, 1, ZoneKind::Battlefield),
            card(SAVANNAH_LIONS, 1, ZoneKind::Battlefield),
            card(MOUNTAIN, 1, ZoneKind::Battlefield),
            card(PLAINS, 1, ZoneKind::Battlefield),
            card(MOUNTAIN, 2, ZoneKind::Battlefield),
        ],
    };
    MagicEngine::new_puzzle(MatchId([21; 16]), [5; 32], pack, &setup).expect("puzzle")
}

/// Every declaration the search offers includes the creature that has to
/// attack, and it offers more than one, because the other creature is still
/// a choice.
#[test]
fn a_creature_that_must_attack_is_in_every_declaration_offered() {
    let live = board();
    let mut world = HypotheticalPosition::new(live, 0, BTreeMap::new());
    world.certify_planning();
    let mut declarations: Vec<Vec<_>> = Vec::new();
    for _ in 0..200 {
        let actions = world
            .legal_actions(64)
            .expect("the position enumerates")
            .actions;
        let attacks: Vec<Vec<_>> = actions
            .iter()
            .filter_map(|action| match &action.kind {
                SimulationActionKind::Attack { attackers, .. } => Some(attackers.clone()),
                _ => None,
            })
            .collect();
        if !attacks.is_empty() {
            declarations = attacks;
            break;
        }
        let quiet = actions
            .iter()
            .find(|action| action.kind == SimulationActionKind::Pass)
            .or_else(|| actions.first())
            .expect("an action")
            .clone();
        world = apply(&world, &quiet);
    }
    assert!(
        !declarations.is_empty(),
        "the declaration was never offered, which is the bug this is about"
    );
    assert!(
        declarations.len() >= 2,
        "the free attacker should still be a choice: {declarations:?}"
    );
    // Exactly one card is in every declaration: the one that has to attack.
    // None of them is the empty declaration, which production would refuse.
    let common = declarations
        .iter()
        .skip(1)
        .fold(declarations[0].clone(), |keep, next| {
            keep.into_iter()
                .filter(|card| next.contains(card))
                .collect()
        });
    assert_eq!(
        common.len(),
        1,
        "exactly the required attacker is in every declaration: {declarations:?}"
    );
}
