//! A Map created by a node-lowered card pays its costs and explores (701.44a).
use super::test_support::{CARDS, FOREST, oracle_fixture_pack, setup_battlefield_with_pack};
use crate::state::ZoneKind;
use crate::{AbilityActivation, MagicCommand, MagicOutcome, Target};
use vizier_core::{MatchId, PlayerId};

#[test]
fn node_component_map_activation_explores() {
    const CREATOR: &str = "00000000-0000-4000-8000-00000000ce01";
    let source = serde_json::json!({
        "oracle_id": CREATOR, "name": "Map Maker", "layout": "normal", "mana_cost": "{0}",
        "type_line": "Creature — Human", "power": "2", "toughness": "2",
        "oracle_text": "{0}: Create a Map token.", "keywords": ["Explore"],
        "all_parts": [{"id":"64839118-09d2-4645-9d3c-f80755ac781f", "component":"token", "name":"Map", "type_line":"Token Artifact — Map", "uri":"https://example.com/map"}]
    });
    let parsed = serde_json::from_value(source.clone()).unwrap();
    let compiled = vizier_content_magic_compiler::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(
            &parsed,
            &vizier_content_magic_compiler::default_ruleset().unwrap(),
        )
        .unwrap();
    assert!(compiled.abilities[0].display.is_some());
    let forest = CARDS.lines().find(|line| line.contains(FOREST)).unwrap();
    let pack = oracle_fixture_pack(&format!("{source}\n{forest}"));
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield_with_pack(MatchId(*b"node-map-test-01"), pack, &[CREATOR], &[]);
    let player = PlayerId(1);
    driver.enter_main(&mut engine);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: first[0],
                ability_ordinal: 0,
            },
        },
    );
    driver.resolve(&mut engine);
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let map = *engine
        .objects_in(battlefield)
        .iter()
        .find(|object| {
            engine
                .state
                .objects()
                .get(**object)
                .is_some_and(crate::state::ObjectState::is_token)
        })
        .expect("Map token");
    let mana = *engine
        .available_mana_abilities(player)
        .first()
        .expect("Forest mana");
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ActivateManaAbility { activation: mana },
    );
    let hand = engine.location(ZoneKind::Hand, Some(player));
    let library = engine.location(ZoneKind::Library, Some(player));
    let before = (
        engine.objects_in(hand).len(),
        engine.objects_in(library).len(),
    );
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: map,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("target decision: {outcome:?}")
    };
    driver.commit(
        &mut engine,
        player,
        choice.choose_single(Target::Object(first[0])).unwrap(),
    );
    assert!(!engine.objects_in(battlefield).contains(&map));
    driver.resolve(&mut engine);
    assert_eq!(engine.objects_in(hand).len(), before.0 + 1);
    assert_eq!(engine.objects_in(library).len(), before.1 - 1);
}
