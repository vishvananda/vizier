//! A selected library set survives suspension and enters simultaneously.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::{MagicEventKind, ObjectRole, ZoneKind};
use crate::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const SEARCH: &str = "00000000-0000-4000-8000-00000000f811";
const BASIC: &str = "00000000-0000-4000-8000-00000000f812";
const OTHER: &str = "00000000-0000-4000-8000-00000000f813";

fn game(library: &[&str]) -> (MagicEngine, Driver) {
    let search = serde_json::json!({"oracle_id": SEARCH, "name": "Search Land", "layout": "normal", "type_line": "Land", "oracle_text": "{T}, Sacrifice this land: Search your library for up to two basic land cards, put them onto the battlefield tapped, then shuffle.", "keywords": []});
    let basic = serde_json::json!({"oracle_id": BASIC, "name": "Search Forest", "layout": "normal", "type_line": "Basic Land — Forest", "oracle_text": "", "keywords": []});
    let other = serde_json::json!({"oracle_id": OTHER, "name": "Search Bear", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Bear", "oracle_text": "", "power": "1", "toughness": "1", "keywords": []});
    let pack = node_fixture_pack(&format!("{search}\n{basic}\n{other}"));
    let card = |oracle: &str, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = std::iter::once(card(SEARCH, ZoneKind::Battlefield))
        .chain(library.iter().map(|id| card(id, ZoneKind::Library)))
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([0xe1; 16]),
        [0xe1; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    (engine, Driver::new())
}

fn activate(engine: &mut MagicEngine, driver: &mut Driver) {
    let source = object_in(engine, None, ZoneKind::Battlefield, SEARCH);
    driver.commit(
        engine,
        PLAYER,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
}

fn shuffles(engine: &MagicEngine) -> usize {
    engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter(|event| matches!(event.kind, MagicEventKind::RegionShuffled(_)))
        .count()
}

#[test]
fn two_selected_lands_survive_a_checkpoint_and_enter_tapped() {
    let (mut engine, mut driver) = game(&[BASIC, BASIC, OTHER]);
    activate(&mut engine, &mut driver);
    let decision = loop {
        match driver.pass_holder(&mut engine) {
            MagicOutcome::SuspendedObjectGroup(decision) => break decision,
            MagicOutcome::Committed(_) => (),
            other => panic!("expected library choice: {other:?}"),
        }
    };
    assert_eq!(decision.candidates.len(), 2);
    assert_eq!(decision.player, PLAYER);
    assert_library_roots(&engine);
    driver.checkpoint(&engine);
    let selected = decision.candidates.clone();
    driver.commit(
        &mut engine,
        PLAYER,
        decision.choose(selected.clone()).unwrap(),
    );
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    assert_eq!(battlefield.len(), 2);
    assert!(battlefield.iter().all(|object| !selected.contains(object) && matches!(&engine.state.objects().get(*object).unwrap().role, ObjectRole::Permanent(p) if p.tapped)));
    assert_eq!(shuffles(&engine), 1);
    assert_recipient_roots(&engine);
}

#[test]
fn a_search_with_no_matches_still_shuffles() {
    let (mut engine, mut driver) = game(&[OTHER]);
    activate(&mut engine, &mut driver);
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        0
    );
    assert_eq!(shuffles(&engine), 1);
    assert_recipient_roots(&engine);
}

#[test]
fn a_search_may_find_nothing_even_when_a_land_matches() {
    let (mut engine, mut driver) = game(&[BASIC, OTHER]);
    activate(&mut engine, &mut driver);
    let decision = loop {
        match driver.pass_holder(&mut engine) {
            MagicOutcome::SuspendedObjectGroup(decision) => break decision,
            MagicOutcome::Committed(_) => (),
            other => panic!("expected library choice: {other:?}"),
        }
    };
    assert_eq!(decision.candidates.len(), 1);
    driver.checkpoint(&engine);
    driver.commit(&mut engine, PLAYER, decision.choose(Vec::new()).unwrap());
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
    assert_eq!(shuffles(&engine), 1);
    assert_recipient_roots(&engine);
}

#[test]
fn an_entry_trigger_retains_its_searcher() {
    const ELF: &str = "00000000-0000-4000-8000-00000000f814";
    let elf = serde_json::json!({"oracle_id": ELF, "name": "Search Elf", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Elf", "oracle_text": "When this creature enters, search your library for a Forest card, put that card onto the battlefield, then shuffle.", "power": "1", "toughness": "1", "keywords": []});
    let basic = serde_json::json!({"oracle_id": BASIC, "name": "Search Forest", "layout": "normal", "type_line": "Basic Land — Forest", "oracle_text": "", "keywords": []});
    let pack = node_fixture_pack(&format!("{elf}\n{basic}"));
    let card = |oracle: &str, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut engine = MagicEngine::new_puzzle(
        MatchId([0xe2; 16]),
        [0xe2; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![card(ELF, ZoneKind::Hand), card(BASIC, ZoneKind::Library)],
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    let elf = object_in(&engine, Some(PLAYER), ZoneKind::Hand, ELF);
    driver.commit(&mut engine, PLAYER, MagicCommand::CastSpell { object: elf });
    let decision = loop {
        match driver.pass_holder(&mut engine) {
            MagicOutcome::SuspendedObjectGroup(decision) => break decision,
            MagicOutcome::Committed(_) => (),
            other => panic!("expected library choice: {other:?}"),
        }
    };
    assert_eq!(decision.player, PLAYER);
    assert_eq!(decision.candidates.len(), 1);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PLAYER,
        decision.choose(decision.candidates.clone()).unwrap(),
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        2
    );
    assert_eq!(shuffles(&engine), 1);
    assert_recipient_roots(&engine);
}

/// Both recipients can reconstruct only the information they were shown.
fn assert_library_roots(engine: &MagicEngine) {
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    for viewer in [PlayerId(1), PlayerId(2)] {
        let cursor = ObservationCursor::new(
            StreamScope {
                session: engine.match_id().0,
                recipient: viewer,
                rules: engine.card_pack().ruleset().hash(),
                content: engine.card_pack().canonical_hash(),
                schema: CURSOR_SCHEMA,
            },
            Position {
                sequence: 0,
                digest: vizier_core::Hash256::ZERO,
            },
        )
        .unwrap();
        let view = engine
            .player_view(
                &mut crate::ViewerProjection::for_player_view(viewer, 7),
                cursor,
                |player, kind| {
                    Some(crate::SemanticLocation {
                        region: crate::SemanticRegionHandle(
                            u64::from(player.0) * 10 + kind as u64 + 1,
                        ),
                        container: None,
                    })
                },
            )
            .expect("recipient export");
        assert_eq!(view.view().viewer, viewer);
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("recipient graph");
        let root = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([u8::try_from(viewer.0).unwrap(); 16]),
            [41; 32],
            engine.card_pack().clone(),
            &graph,
            &crate::game::test_support::recipient_truth(engine, &graph),
        );
        if viewer == PLAYER {
            let rebuilt = root.expect("searcher's independent root").0;
            assert_eq!(rebuilt.semantic_reference_graph(viewer).unwrap(), graph);
        } else {
            assert!(
                matches!(root, Err(crate::SimulationError::IncompleteKnowledge)),
                "opponent must not reconstruct concealed choice"
            );
        }
    }
}

#[test]
fn greater_tanuki_channels_from_the_hand_then_searches() {
    const TANUKI: &str = "b2d19232-9a80-4ea2-9aa7-c47b4719106c";
    let tanuki = serde_json::json!({"oracle_id": TANUKI, "name": "Greater Tanuki", "layout": "normal", "mana_cost": "{4}{G}{G}", "type_line": "Enchantment Creature — Dog", "oracle_text": "Trample\nChannel — {2}{G}, Discard this card: Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.", "power": "6", "toughness": "5", "keywords": ["Trample", "Channel"]});
    let basic = serde_json::json!({"oracle_id": BASIC, "name": "Search Forest", "layout": "normal", "type_line": "Basic Land — Forest", "oracle_text": "", "keywords": []});
    let pack = node_fixture_pack(&format!("{tanuki}\n{basic}"));
    let card = |oracle: &str, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card(TANUKI, ZoneKind::Hand),
        card(BASIC, ZoneKind::Battlefield),
        card(BASIC, ZoneKind::Battlefield),
        card(BASIC, ZoneKind::Battlefield),
        card(BASIC, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([0xe3; 16]),
        [0xe3; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    for _ in 0..3 {
        let mana = *engine
            .available_mana_abilities(PLAYER)
            .first()
            .expect("untapped Forest");
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ActivateManaAbility { activation: mana },
        );
    }
    let source = object_in(&engine, Some(PLAYER), ZoneKind::Hand, TANUKI);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    let _discarded = object_in(&engine, Some(PLAYER), ZoneKind::Graveyard, TANUKI);
    let decision = loop {
        match driver.pass_holder(&mut engine) {
            MagicOutcome::SuspendedObjectGroup(decision) => break decision,
            MagicOutcome::Committed(_) => (),
            other => panic!("expected Channel search: {other:?}"),
        }
    };
    assert_eq!(decision.player, PLAYER);
    assert_eq!(decision.candidates.len(), 1);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PLAYER,
        decision.choose(decision.candidates.clone()).unwrap(),
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        4
    );
    assert_eq!(shuffles(&engine), 1);
    assert_recipient_roots(&engine);
}
