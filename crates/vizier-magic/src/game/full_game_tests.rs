//! Complete two-player games through the public engine API.

use vizier_core::{MatchId, PlayerId};

use super::test_support::{BOLT, Driver, MOUNTAIN, object_in};
use crate::state::{EndReason, MagicEventKind, MatchStatus, WinLossDraw, ZoneKind};
use crate::{
    CardPack, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation,
    Target,
};

const CARDPACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cardpacks/vertical-slice.vzc"
));
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const COLOSSUS: &str = "00000000-0000-4000-8000-000000000017";

fn complete_engine(
    match_id: MatchId,
    p1_deck: &[&str],
    p2_deck: &[&str],
    opening_hand: usize,
) -> MagicEngine {
    let pack = CardPack::from_artifact(CARDPACK).expect("card pack");
    let deck = |oracles: &[&str]| {
        oracles
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("definition"))
            .collect()
    };
    MagicEngine::new_complete_match(
        match_id,
        [1; 32],
        pack.clone(),
        [(PlayerId(1), deck(p1_deck)), (PlayerId(2), deck(p2_deck))],
        opening_hand,
    )
    .expect("complete match")
}

#[test]
fn complete_game_combines_combat_and_spell_damage() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = complete_engine(
        MatchId(*b"complete-game-01"),
        &[MOUNTAIN, BOLT, MOUNTAIN, COLOSSUS],
        &[ISLAND, ISLAND, ISLAND, ISLAND],
        3,
    );
    let initial = engine.state().clone();
    let mut driver = Driver::new();

    driver.commit(&mut engine, p1, MagicCommand::KeepOpeningHand);
    driver.commit(&mut engine, p2, MagicCommand::KeepOpeningHand);
    driver.pass_window(&mut engine);
    let mountain = object_in(&engine, Some(p1), ZoneKind::Hand, MOUNTAIN);
    driver.commit(&mut engine, p1, MagicCommand::PlayLand { object: mountain });
    let mountain = object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN);
    driver.commit(
        &mut engine,
        p1,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: mountain,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let colossus = object_in(&engine, Some(p1), ZoneKind::Hand, COLOSSUS);
    driver.commit(
        &mut engine,
        p1,
        MagicCommand::CastSpell { object: colossus },
    );
    driver.pass_window(&mut engine);
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);

    for _ in 0..4 {
        driver.pass_window(&mut engine);
    }
    let colossus = object_in(&engine, None, ZoneKind::Battlefield, COLOSSUS);
    driver.commit(
        &mut engine,
        p1,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![colossus],
            defender: p2,
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    driver.commit(
        &mut engine,
        p2,
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    driver.pass_window(&mut engine);
    assert_eq!(engine.state().root_instance().players[&p2].life.get(), 3);
    driver.pass_window(&mut engine);

    let mountain = object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN);
    driver.commit(
        &mut engine,
        p1,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: mountain,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let bolt = object_in(&engine, Some(p1), ZoneKind::Hand, BOLT);
    let cast = driver.submit(
        &mut engine,
        p1,
        MagicCommand::CastSpell { object: bolt },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = cast else {
        panic!("expected target decision, got {cast:?}");
    };
    driver.commit(
        &mut engine,
        p1,
        decision
            .choose_single(Target::Player(p2))
            .expect("legal target"),
    );
    driver.pass_window(&mut engine);

    assert_terminal(&engine, p1, p2, 0, EndReason::LifeTotal);
    assert!(matches!(
        driver.submit(&mut engine, p1, MagicCommand::PassPriority, String::new()),
        MagicOutcome::Rejected(CommandRejection::GameEnded)
    ));
    assert!(engine.batches().iter().any(|batch| {
        batch
            .events
            .iter()
            .any(|event| matches!(event.kind, MagicEventKind::CardsDrawn { .. }))
    }));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state().clone()
    );
}

#[test]
fn complete_game_ends_on_empty_library_draw() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = complete_engine(
        MatchId(*b"complete-game-02"),
        &[MOUNTAIN, MOUNTAIN],
        &[ISLAND],
        1,
    );
    let initial = engine.state().clone();
    let mut driver = Driver::new();

    driver.commit(&mut engine, p1, MagicCommand::KeepOpeningHand);
    driver.commit(&mut engine, p2, MagicCommand::KeepOpeningHand);
    driver.finish_turn(&mut engine);
    driver.pass_window(&mut engine);

    assert_terminal(&engine, p1, p2, 20, EndReason::EmptyLibrary);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state().clone()
    );
}

fn assert_terminal(
    engine: &MagicEngine,
    winner: PlayerId,
    loser: PlayerId,
    loser_life: i64,
    expected_reason: EndReason,
) {
    assert_eq!(
        engine.state().root_instance().players[&loser].life.get(),
        loser_life
    );
    let MatchStatus::Ended {
        outcomes, reason, ..
    } = engine.state().status()
    else {
        panic!("match did not end");
    };
    assert_eq!(*reason, expected_reason);
    assert!(
        outcomes
            .iter()
            .any(|outcome| { outcome.player == winner && outcome.result == WinLossDraw::Win })
    );
    assert!(
        outcomes
            .iter()
            .any(|outcome| { outcome.player == loser && outcome.result == WinLossDraw::Loss })
    );
}
