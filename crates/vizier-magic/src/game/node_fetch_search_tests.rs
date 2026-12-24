//! Fetchland choices preserve their paid cost and bounded group continuation.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::{MagicEventKind, ZoneKind};
use crate::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const FETCH: &str = "09dd85aa-47bc-4713-a9b9-8b52ff2285ed";
const FOREST: &str = "00000000-0000-4000-8000-00000000fa11";
const ISLAND: &str = "00000000-0000-4000-8000-00000000fa12";
const DUAL: &str = "00000000-0000-4000-8000-00000000fa13";
const MOUNTAIN: &str = "00000000-0000-4000-8000-00000000fa14";

#[test]
fn fetchland_union_retains_group_choice_cost_and_checkpoint() {
    let fetch = serde_json::json!({"oracle_id": FETCH, "name": "Misty Rainforest", "layout": "normal", "type_line": "Land", "oracle_text": "{T}, Pay 1 life, Sacrifice this land: Search your library for a Forest or Island card, put it onto the battlefield, then shuffle.", "keywords": []});
    let forest = serde_json::json!({"oracle_id": FOREST, "name": "Test Forest", "layout": "normal", "type_line": "Basic Land — Forest", "oracle_text": "", "keywords": []});
    let island = serde_json::json!({"oracle_id": ISLAND, "name": "Test Island", "layout": "normal", "type_line": "Basic Land — Island", "oracle_text": "", "keywords": []});
    let dual = serde_json::json!({"oracle_id": DUAL, "name": "Test Dual", "layout": "normal", "type_line": "Land — Forest Island", "oracle_text": "{T}: Add {G}.", "keywords": []});
    let mountain = serde_json::json!({"oracle_id": MOUNTAIN, "name": "Test Mountain", "layout": "normal", "type_line": "Basic Land — Mountain", "oracle_text": "", "keywords": []});
    let pack = node_fixture_pack(&format!("{fetch}\n{forest}\n{island}\n{dual}\n{mountain}"));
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
            MatchId([0xfa; 16]),
            [0xfa; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![
                    card(FETCH, ZoneKind::Battlefield),
                    card(FOREST, ZoneKind::Library),
                    card(ISLAND, ZoneKind::Library),
                    card(DUAL, ZoneKind::Library),
                    card(MOUNTAIN, ZoneKind::Library),
                ],
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        let fetch = object_in(&engine, None, ZoneKind::Battlefield, FETCH);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: fetch,
                    ability_ordinal: 0,
                },
            },
        );
        assert_eq!(engine.player(PLAYER).unwrap().life.get(), 19);
        object_in(&engine, Some(PLAYER), ZoneKind::Graveyard, FETCH);
        let decision = loop {
            match driver.pass_holder(&mut engine) {
                MagicOutcome::SuspendedObjectGroup(decision) => break decision,
                MagicOutcome::Committed(_) => (),
                other => panic!("expected library selection group: {other:?}"),
            }
        };
        assert_eq!(
            decision.kind,
            crate::ObjectGroupChoiceKind::LibrarySelection
        );
        assert_eq!(
            (decision.minimum, decision.maximum, decision.ordered),
            (0, 1, false)
        );
        let forest = object_in(&engine, Some(PLAYER), ZoneKind::Library, FOREST);
        let island = object_in(&engine, Some(PLAYER), ZoneKind::Library, ISLAND);
        let dual = object_in(&engine, Some(PLAYER), ZoneKind::Library, DUAL);
        let mountain = object_in(&engine, Some(PLAYER), ZoneKind::Library, MOUNTAIN);
        assert_eq!(decision.candidates.len(), 3);
        for object in [forest, island, dual] {
            assert!(decision.candidates.contains(&object));
        }
        assert!(decision.choose(vec![mountain]).is_none());
        let rejected = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::ChooseObjectGroup {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                objects: vec![mountain],
            },
            "ineligible search result".to_owned(),
        );
        assert!(
            matches!(rejected, MagicOutcome::Rejected(_)),
            "{rejected:?}"
        );
        assert_eq!(engine.pending_object_group_decision().unwrap(), decision);
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        let command = if choose {
            decision.choose(vec![dual]).unwrap()
        } else {
            decision.choose(Vec::new()).unwrap()
        };
        driver.commit(&mut engine, PLAYER, command);
        if choose {
            object_in(&engine, None, ZoneKind::Battlefield, DUAL);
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

#[test]
fn fetchland_union_rejects_an_unpayable_life_cost_without_sacrifice() {
    let source = serde_json::json!({"oracle_id": FETCH, "name": "Costly Search Land", "layout": "normal", "type_line": "Land", "oracle_text": "{T}, Pay 2 life, Sacrifice this land: Search your library for a Forest or Island card, put it onto the battlefield, then shuffle.", "keywords": []});
    let forest = serde_json::json!({"oracle_id": FOREST, "name": "Test Forest", "layout": "normal", "type_line": "Basic Land — Forest", "oracle_text": "", "keywords": []});
    let pack = node_fixture_pack(&format!("{source}\n{forest}"));
    let card = |oracle: &str, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut engine = MagicEngine::new_puzzle(
        MatchId([0xfb; 16]),
        [0xfb; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [1, 20],
            cards: vec![
                card(FETCH, ZoneKind::Battlefield),
                card(FOREST, ZoneKind::Library),
            ],
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    let source = object_in(&engine, None, ZoneKind::Battlefield, FETCH);
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 1);
    assert_eq!(
        object_in(&engine, None, ZoneKind::Battlefield, FETCH),
        source
    );
    object_in(&engine, Some(PLAYER), ZoneKind::Library, FOREST);
    assert_recipient_roots(&engine);
}
