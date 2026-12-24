//! Node keyword actions resolve their rules-defined decisions and boundaries.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, MagicOutcome};
use vizier_core::{MatchId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OTHER: PlayerId = PlayerId(2);
const DREAD: &str = "00000000-0000-4000-8000-00000000af13";

/// Manifest dread exposes the two-card choice only to its player (701.62a).
#[test]
fn manifest_dread_choice_from_node_is_private() {
    let source = format!(
        r#"{{"oracle_id":"{DREAD}","name":"Dread Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Sorcery","oracle_text":"Manifest dread.","keywords":["Manifest dread"]}}"#
    );
    let pack = node_fixture_pack(&source);
    let id = pack.id_for_oracle(DREAD).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"node-dread-00001"),
        [32; 32],
        pack,
        [(PLAYER, vec![id; 12]), (OTHER, vec![id; 12])],
        2,
    )
    .unwrap();
    let mut driver = Driver::new();
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, DREAD);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
    );
    driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectChoice(choice) = driver.pass_holder(&mut engine) else {
        panic!("private choice")
    };
    assert_eq!(choice.candidates.len(), 2);
    assert!(engine.project(PLAYER).object_choice.is_some());
    assert!(engine.project(OTHER).object_choice.is_none());
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PLAYER,
        choice.choose(choice.candidates[0]).unwrap(),
    );
    // A face-down permanent is opaque to the opponent. Supply its physical
    // identity as a hypothesis, without exposing it in the recipient graph.
    for viewer in [PLAYER, OTHER] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let mut truth = super::test_support::recipient_truth(&engine, &graph);
        for row in graph
            .battlefield
            .iter()
            .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        {
            if matches!(
                row.representation,
                crate::SemanticRowRepresentation::OpaqueFaceDown(_)
            ) {
                truth.opaque_cards.insert(row.handle, id);
            }
        }
        let root = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([u8::try_from(viewer.0).unwrap(); 16]),
            [41; 32],
            engine.card_pack().clone(),
            &graph,
            &truth,
        )
        .expect("independent manifest root")
        .0;
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PLAYER)))
            .len(),
        2
    );
}

/// Incubate creates the linked transforming token with the requested counters
/// (rules 701.53a and 111.10i).
#[test]
fn incubate_from_node_creates_a_countered_token() {
    const INCUBATE: &str = "00000000-0000-4000-8000-00000000af14";
    let source = format!(
        r#"{{"oracle_id":"{INCUBATE}","name":"Incubate Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Sorcery","oracle_text":"Incubate 3.","keywords":["Incubate","Transform"]}}"#
    );
    let pack = node_fixture_pack(&source);
    let id = pack.id_for_oracle(INCUBATE).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"node-incubate-01"),
        [33; 32],
        pack,
        [(PLAYER, vec![id; 12]), (OTHER, vec![id; 12])],
        1,
    )
    .unwrap();
    let mut driver = Driver::new();
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, INCUBATE);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
    );
    driver.resolve(&mut engine);
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    assert_eq!(battlefield.len(), 1);
    let token = engine.state.objects().get(battlefield[0]).unwrap();
    assert!(token.is_token());
    assert_eq!(
        token
            .counters
            .get(&super::PLUS_ONE_PLUS_ONE_COUNTER)
            .unwrap()
            .get(),
        3
    );
    assert_recipient_roots(&engine);
}

/// Recruit draws, discards and creates a Soldier for a nonland discard (701.70a).
#[test]
fn recruit_from_node_draws_discards_and_creates_a_soldier() {
    const RECRUIT: &str = "00000000-0000-4000-8000-00000000af15";
    let source = format!(
        r#"{{"oracle_id":"{RECRUIT}","name":"Recruit Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Sorcery","oracle_text":"Recruit.","keywords":["Recruit"]}}"#
    );
    let pack = node_fixture_pack(&source);
    let id = pack.id_for_oracle(RECRUIT).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"node-recruit-001"),
        [34; 32],
        pack,
        [(PLAYER, vec![id; 12]), (OTHER, vec![id; 12])],
        2,
    )
    .unwrap();
    let mut driver = Driver::new();
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, RECRUIT);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
    );
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    let choice = engine
        .pending_object_choice_decision()
        .expect("discard choice");
    assert!(!choice.candidates.is_empty());
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PLAYER,
        choice.choose(choice.candidates[0]).unwrap(),
    );
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    assert_eq!(battlefield.len(), 1);
    assert!(
        engine
            .state
            .objects()
            .get(battlefield[0])
            .unwrap()
            .is_token()
    );
    assert_recipient_roots(&engine);
}

/// Discover may put the qualifying exiled card into hand (701.57a).
#[test]
fn discover_from_node_can_put_the_found_card_in_hand() {
    const DISCOVER: &str = "00000000-0000-4000-8000-00000000af16";
    let source = format!(
        r#"{{"oracle_id":"{DISCOVER}","name":"Discover Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Sorcery","oracle_text":"Discover 3.","keywords":["Discover"]}}"#
    );
    let pack = node_fixture_pack(&source);
    let id = pack.id_for_oracle(DISCOVER).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"node-discover-01"),
        [35; 32],
        pack,
        [(PLAYER, vec![id; 12]), (OTHER, vec![id; 12])],
        2,
    )
    .unwrap();
    let mut driver = Driver::new();
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, DISCOVER);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
    );
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    let choice = engine
        .pending_object_choice_decision()
        .expect("discover choice");
    assert_eq!(choice.candidates.len(), 1);
    driver.checkpoint(&engine);
    driver.next_command = engine.pending_command_id().unwrap().0;
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::DecisionCancellation {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
        },
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PLAYER)))
            .len(),
        2
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .is_empty()
    );
    assert_recipient_roots(&engine);
}

/// Bolster selects the controlled creature with least toughness (701.39a).
#[test]
fn bolster_from_node_chooses_the_least_tough_creature() {
    use crate::{PuzzleCard, PuzzleSetup};
    const SPELL: &str = "00000000-0000-4000-8000-00000000af17";
    const SMALL: &str = "00000000-0000-4000-8000-00000000af18";
    const LARGE: &str = "00000000-0000-4000-8000-00000000af19";
    let lines = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Bolster Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Sorcery","oracle_text":"Bolster 2.","keywords":["Bolster"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Small Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bear","power":"2","toughness":"1","oracle_text":"{{0}}: You gain 1 life."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Large Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bear","power":"2","toughness":"4","oracle_text":"{{0}}: You gain 1 life."}}"#
        ),
        SPELL, SMALL, LARGE
    );
    let pack = node_fixture_pack(&lines);
    let place = |id, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![
            place(SPELL, ZoneKind::Hand),
            place(SMALL, ZoneKind::Battlefield),
            place(LARGE, ZoneKind::Battlefield),
            place(SPELL, ZoneKind::Library),
        ],
    };
    let mut engine =
        MagicEngine::new_puzzle(MatchId(*b"node-bolster-001"), [36; 32], pack, &setup).unwrap();
    let small = object_in(&engine, None, ZoneKind::Battlefield, SMALL);
    let large = object_in(&engine, None, ZoneKind::Battlefield, LARGE);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
    );
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    let choice = engine
        .pending_object_choice_decision()
        .expect("bolster choice");
    assert_eq!(choice.candidates, vec![small]);
    assert!(choice.choose(large).is_none());
    driver.checkpoint(&engine);
    driver.commit(&mut engine, PLAYER, choice.choose(small).unwrap());
    let counters = &engine.state.objects().get(small).unwrap().counters;
    assert_eq!(
        counters
            .get(&super::PLUS_ONE_PLUS_ONE_COUNTER)
            .unwrap()
            .get(),
        2
    );
    assert_recipient_roots(&engine);
}

/// Venturing puts a dungeon's first room on the stack (701.49a).
#[test]
fn venture_from_node_enters_a_dungeon() {
    use super::test_support::{CARDS, setup_battlefield_with_pack};
    use crate::{AbilityActivation, CardPack, VentureOption};
    use vizier_content_magic_compiler::{
        OracleGrammarCompiler, default_ruleset, oracle_node::CompilePath,
    };
    const DEVICE: &str = "00000000-0000-4000-8000-00000000af20";
    let device = serde_json::json!({"oracle_id": DEVICE, "name": "Venture Probe", "layout": "normal", "type_line": "Artifact", "oracle_text": "{0}: Venture into the dungeon."});
    let source = serde_json::from_value(device.clone()).unwrap();
    let (path, compiled) = OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &default_ruleset().unwrap());
    assert_eq!(path, CompilePath::Node);
    compiled.unwrap();
    let dungeon = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000af21", "name":"Probe Dungeon", "layout":"normal", "type_line":"Dungeon", "oracle_text":"Entry — You gain 1 life. (Leads to: Bottom)\nBottom — You gain 1 life."});
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{dungeon}\n{device}")).unwrap();
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield_with_pack(MatchId(*b"node-venture-001"), pack, &[DEVICE], &[]);
    driver.enter_main(&mut engine);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: first[0],
                ability_ordinal: 0,
            },
        },
    );
    driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedVenture(choice) = driver.pass_holder(&mut engine) else {
        panic!("dungeon choice")
    };
    let dungeon = *engine.pack.catalog().dungeons.keys().next().unwrap();
    driver.commit(
        &mut engine,
        PLAYER,
        choice.choose(VentureOption::Dungeon(dungeon)).unwrap(),
    );
    driver.resolve(&mut engine);
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 21);
    assert_recipient_roots(&engine);
}

#[test]
fn repeated_incubation_counts_the_controllers_lands_on_resolution() {
    use crate::{PuzzleCard, PuzzleSetup};
    const INCUBATE: &str = "00000000-0000-4000-8000-00000000af23";
    let source = serde_json::json!({
        "oracle_id": INCUBATE,
        "name":"Incubation Probe", "layout":"normal", "mana_cost":"{0}", "type_line":"Sorcery",
        "oracle_text":"Incubate X twice, where X is the number of lands you control.",
        "keywords":["Incubate", "Transform"],
    });
    let land = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000af24", "name": "Forest",
        "layout":"normal", "type_line":"Basic Land — Forest", "oracle_text":"", "produced_mana":["G"],
    });
    let pack = node_fixture_pack(&format!("{source}\n{land}"));
    let spell = pack.id_for_oracle(INCUBATE).unwrap();
    let land = pack.id_for_name("Forest").unwrap();
    for count in [0, 2] {
        let place = |owner, definition, zone| PuzzleCard {
            definition,
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut cards = vec![
            place(PLAYER, spell, ZoneKind::Hand),
            place(OTHER, land, ZoneKind::Battlefield),
        ];
        cards.extend((0..count).map(|_| place(PLAYER, land, ZoneKind::Battlefield)));
        let mut engine = MagicEngine::new_puzzle(
            MatchId(*b"node-incubate-02"),
            [44; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, INCUBATE);
        driver.commit(&mut engine, PLAYER, MagicCommand::CastSpell { object });
        driver.resolve(&mut engine);
        let counters: Vec<_> = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .map(|id| engine.state.objects().get(*id).unwrap())
            .filter(|object| object.is_token())
            .map(|token| {
                token
                    .counters
                    .get(&super::PLUS_ONE_PLUS_ONE_COUNTER)
                    .map_or(0, |v| v.get())
            })
            .collect();
        assert_eq!(counters, [count, count]);
        assert_recipient_roots(&engine);
    }
}
