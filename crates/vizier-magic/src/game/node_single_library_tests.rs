//! A single-card search preserves its object-choice contract.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::{MagicEventKind, ObjectRole, ZoneKind};
use crate::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const SEARCH: &str = "a75445d3-1303-4bb5-89ad-26ea93fecd48";
const BASIC: &str = "00000000-0000-4000-8000-00000000f812";
const OTHER: &str = "00000000-0000-4000-8000-00000000f813";

fn game() -> (MagicEngine, Driver) {
    let search = serde_json::json!({"oracle_id": SEARCH, "name": "Evolving Wilds", "layout": "normal", "type_line": "Land", "oracle_text": "{T}, Sacrifice this land: Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.", "keywords": []});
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
    let engine = MagicEngine::new_puzzle(
        MatchId([0xe3; 16]),
        [0xe3; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                card(SEARCH, ZoneKind::Battlefield),
                card(BASIC, ZoneKind::Library),
                card(OTHER, ZoneKind::Library),
            ],
        },
    )
    .unwrap();
    (engine, Driver::new())
}

#[test]
fn evolving_wilds_keeps_single_object_choice_and_resumes_after_checkpoint() {
    for choose in [true, false] {
        let (mut engine, mut driver) = game();
        let source = object_in(&engine, None, ZoneKind::Battlefield, SEARCH);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        let decision = loop {
            match driver.pass_holder(&mut engine) {
                MagicOutcome::SuspendedObjectChoice(decision) => break decision,
                MagicOutcome::Committed(_) => (),
                other => panic!("expected single-object library choice: {other:?}"),
            }
        };
        assert_eq!(decision.player, PLAYER);
        assert_eq!(decision.candidates.len(), 1);
        let other = object_in(&engine, Some(PLAYER), ZoneKind::Library, OTHER);
        assert!(decision.choose(other).is_none());
        let rejected = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::ChooseObject {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                object: other,
            },
            "invalid library choice".to_owned(),
        );
        assert!(
            matches!(rejected, MagicOutcome::Rejected(_)),
            "{rejected:?}"
        );
        assert_library_roots(&engine);
        driver.checkpoint(&engine);
        let command = if choose {
            decision.choose(decision.candidates[0]).unwrap()
        } else {
            decision.cancel()
        };
        driver.commit(&mut engine, PLAYER, command);
        let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
        assert_eq!(battlefield.len(), usize::from(choose));
        if choose {
            assert!(
                matches!(&engine.state.objects().get(battlefield[0]).unwrap().role, ObjectRole::Permanent(p) if p.tapped)
            );
        }
        assert_eq!(
            engine
                .batches()
                .iter()
                .flat_map(|batch| &batch.events)
                .filter(|event| matches!(event.kind, MagicEventKind::RegionShuffled(_)))
                .count(),
            1
        );
        assert_recipient_roots(&engine);
    }
}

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
fn typecycling_uses_a_single_choice_and_reveals_the_found_card() {
    let search = serde_json::json!({"oracle_id": SEARCH, "name": "Search Cycler", "layout": "normal", "type_line": "Creature — Elf", "oracle_text": "Basic landcycling {0}", "power": "1", "toughness": "1", "keywords": ["Basic landcycling", "Typecycling"]});
    let basic = serde_json::json!({"oracle_id": BASIC, "name": "Search Forest", "layout": "normal", "type_line": "Basic Land — Forest", "oracle_text": "", "keywords": []});
    let other = serde_json::json!({"oracle_id": OTHER, "name": "Search Bear", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Bear", "oracle_text": "", "power": "1", "toughness": "1", "keywords": []});
    let pack = node_fixture_pack(&format!("{search}\n{basic}\n{other}"));
    for choose in [false, true] {
        let card = |oracle: &str, zone| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PLAYER,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut engine = MagicEngine::new_puzzle(
            MatchId([0xe7; 16]),
            [0xe7; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![
                    card(SEARCH, ZoneKind::Hand),
                    card(BASIC, ZoneKind::Library),
                    card(OTHER, ZoneKind::Library),
                ],
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        let source = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SEARCH);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        let decision = loop {
            match driver.pass_holder(&mut engine) {
                MagicOutcome::SuspendedObjectChoice(decision) => break decision,
                MagicOutcome::Committed(_) => (),
                other => panic!("expected single-object library choice: {other:?}"),
            }
        };
        assert_eq!(decision.player, PLAYER);
        assert_eq!(decision.candidates.len(), 1);
        let other = object_in(&engine, Some(PLAYER), ZoneKind::Library, OTHER);
        assert!(decision.choose(other).is_none());
        let rejected = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::ChooseObject {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                object: other,
            },
            "invalid typecycling choice".to_owned(),
        );
        assert!(
            matches!(rejected, MagicOutcome::Rejected(_)),
            "{rejected:?}"
        );
        assert_library_roots(&engine);
        driver.checkpoint(&engine);
        let command = if choose {
            decision.choose(decision.candidates[0]).unwrap()
        } else {
            decision.cancel()
        };
        driver.commit(&mut engine, PLAYER, command);
        object_in(&engine, Some(PLAYER), ZoneKind::Graveyard, SEARCH);
        if choose {
            let found = object_in(&engine, Some(PLAYER), ZoneKind::Hand, BASIC);
            assert!(
                engine
                    .rules_query()
                    .object_knowledge(PlayerId(2), found)
                    .contains(crate::state::KnowledgeMask::DEFINITION)
            );
        }
        assert_eq!(
            engine
                .batches()
                .iter()
                .flat_map(|batch| &batch.events)
                .filter(|event| matches!(event.kind, MagicEventKind::RegionShuffled(_)))
                .count(),
            1
        );
        assert_recipient_roots(&engine);
    }
}
