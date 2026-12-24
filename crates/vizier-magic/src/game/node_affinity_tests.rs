//! Affinity changes the generic payment as the spell is cast (rule 702.41a).
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const SPELL: &str = "00000000-0000-4000-8000-00000000bc01";
const ARTIFACT: &str = "00000000-0000-4000-8000-00000000bc02";

fn game(artifacts: usize) -> (MagicEngine, Driver) {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Affinity Witness","layout":"normal","mana_cost":"{{2}}","type_line":"Creature — Golem","power":"2","toughness":"2","oracle_text":"Affinity for artifacts","keywords":["Affinity"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Artifact Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact","oracle_text":"{{0}}: You gain 1 life."}}"#
        ),
        SPELL, ARTIFACT
    );
    let pack = node_fixture_pack(&source);
    let place = |id, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        place(SPELL, ZoneKind::Hand),
        place(SPELL, ZoneKind::Library),
    ];
    cards.extend((0..artifacts).map(|_| place(ARTIFACT, ZoneKind::Battlefield)));
    let engine = MagicEngine::new_puzzle(
        MatchId([39; 16]),
        [39; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    (engine, Driver::new())
}

#[test]
fn artifact_affinity_counts_only_permanents_and_requires_the_remaining_payment() {
    let (mut engine, mut driver) = game(2);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
    );
    driver.resolve(&mut engine);
    object_in(&engine, None, ZoneKind::Battlefield, SPELL);
    assert_recipient_roots(&engine);

    let (mut engine, mut driver) = game(1);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    assert_recipient_roots(&engine);
}

/// A subtype affinity counts controlled permanents of that subtype, including
/// nonbasic land subtypes (rule 702.41a).
#[test]
fn town_affinity_counts_controlled_towns() {
    const TOWN: &str = "00000000-0000-4000-8000-00000000bc03";
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Town Affinity Witness","layout":"normal","mana_cost":"{{2}}","type_line":"Sorcery","oracle_text":"Affinity for Towns\nDraw a card.","keywords":["Affinity"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Town Witness","layout":"normal","type_line":"Land — Town","oracle_text":"{{T}}: Add {{C}}."}}"#
        ),
        SPELL, TOWN
    );
    let pack = node_fixture_pack(&source);
    let place = |id, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        place(SPELL, ZoneKind::Hand),
        place(SPELL, ZoneKind::Library),
        place(TOWN, ZoneKind::Battlefield),
        place(TOWN, ZoneKind::Battlefield),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId(*b"node-town-cost01"),
        [40; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
    );
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PLAYER)))
            .len(),
        1
    );
    assert_recipient_roots(&engine);
}
