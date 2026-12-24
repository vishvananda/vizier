//! Printed fetchland uses the same command and observations at both boundaries.
use crate::player_view_retained_cost_tests::native_case;

#[test]
fn misty_rainforest_preserves_its_choice_cost_and_shuffle() {
    use crate::ExecutionPath;
    let source = include_bytes!("testdata/fetchland-union-original.mtg");
    let card = serde_json::from_value(serde_json::json!({
        "oracle_id": "09dd85aa-47bc-4713-a9b9-8b52ff2285ed", "name": "Misty Rainforest",
        "layout": "normal", "type_line": "Land", "keywords": [],
        "oracle_text": "{T}, Pay 1 life, Sacrifice this land: Search your library for a Forest or Island card, put it onto the battlefield, then shuffle."
    })).unwrap();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source], &[card]).unwrap();
    let native = run(
        native_case(source).as_bytes(),
        "fetchland-union",
        ExecutionPath::Native,
    );
    let recipient = run(source, "fetchland-union", ExecutionPath::PlayerView);
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(native.output, recipient.output);
    let observation = std::str::from_utf8(&native.output).unwrap();
    for fact in include_str!("testdata/fetchland-union-original.check")
        .lines()
        .skip(1)
    {
        assert!(
            crate::player_view_retained_cost_tests::private_fact_matches(observation, fact),
            "{fact}\n{observation}"
        );
    }
}

#[test]
fn original_panorama_search_agrees_at_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "printed Panorama",
        include_bytes!(
            "../../../compliance/cases/foundation/library-movement/activation-search-subtype-alternatives.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/library-movement/activation-search-subtype-alternatives.check"
        ),
    )]);
}

#[test]
fn original_mana_value_searches_match_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "entry-search-mana-value-equal",
            include_bytes!(
                "../../../compliance/cases/foundation/library-movement/entry-search-mana-value-equal.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/library-movement/entry-search-mana-value-equal.check"
            ),
        ),
        (
            "entry-search-mana-value-disjunction",
            include_bytes!(
                "../../../compliance/cases/foundation/library-movement/entry-search-mana-value-disjunction.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/library-movement/entry-search-mana-value-disjunction.check"
            ),
        ),
        (
            "entry-search-mana-value-declined",
            include_bytes!(
                "../../../compliance/cases/foundation/library-movement/entry-search-mana-value-declined.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/library-movement/entry-search-mana-value-declined.check"
            ),
        ),
        (
            "entry-search-split-mana-value",
            include_bytes!(
                "../../../compliance/cases/foundation/library-movement/entry-search-split-mana-value.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/library-movement/entry-search-split-mana-value.check"
            ),
        ),
    ]);
}

#[test]
fn printed_seahawk_named_search_matches_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "Screaming Seahawk",
        include_bytes!("testdata/seahawk-name-search.mtg"),
        include_str!("testdata/seahawk-name-search.check"),
    )]);
}

#[test]
fn printed_giant_harbinger_search_top_matches_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "Giant Harbinger",
        include_bytes!("testdata/giant-harbinger-search-top.mtg"),
        include_str!("testdata/giant-harbinger-search-top.check"),
    )]);
}

#[test]
fn printed_monument_nonoptional_search_matches_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "Jeskai Monument",
        include_bytes!("testdata/jeskai-monument-search.mtg"),
        include_str!("testdata/jeskai-monument-search.check"),
    )]);
}

#[test]
fn printed_solemn_entry_search_matches_both_recipients() {
    use crate::ExecutionPath;
    let source = include_bytes!("testdata/solemn-entry-search.mtg");
    let card = serde_json::from_value(serde_json::json!({
        "oracle_id": "00c0543c-2a1f-4425-8283-4062d74a1637", "name": "Solemn Simulacrum",
        "layout": "normal", "mana_cost": "{4}", "type_line": "Artifact Creature — Golem",
        "oracle_text": "When this creature enters, you may search your library for a basic land card, put that card onto the battlefield tapped, then shuffle.\nWhen this creature dies, you may draw a card.",
        "power": "2", "toughness": "2", "keywords": []
    })).unwrap();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source], &[card]).unwrap();
    let native = run(
        native_case(source).as_bytes(),
        "Solemn Simulacrum",
        ExecutionPath::Native,
    );
    let recipient = run(source, "Solemn Simulacrum", ExecutionPath::PlayerView);
    for outcome in [&native, &recipient] {
        assert_eq!(
            outcome.code,
            0,
            "{}",
            String::from_utf8_lossy(&outcome.output)
        );
    }
    assert_eq!(native.output, recipient.output);
    let observation = std::str::from_utf8(&native.output).unwrap();
    for fact in include_str!("testdata/solemn-entry-search.check")
        .lines()
        .skip(1)
    {
        assert!(
            crate::player_view_retained_cost_tests::private_fact_matches(observation, fact),
            "{fact}\n{observation}"
        );
    }
}

#[test]
fn printed_heliods_pilgrim_search_matches_both_recipients() {
    use crate::ExecutionPath;
    let source = include_bytes!("testdata/heliods-pilgrim-search.mtg");
    let cards = [serde_json::json!({
        "oracle_id": "0fe01c7d-f435-44c1-82f1-0ec2c47d4704", "name": "Heliod's Pilgrim",
        "layout": "normal", "mana_cost": "{2}{W}", "type_line": "Creature — Human Cleric",
        "oracle_text": "When this creature enters, you may search your library for an Aura card, reveal it, put it into your hand, then shuffle.",
        "power": "1", "toughness": "2", "keywords": []
    }), serde_json::json!({
        "oracle_id": "5f5e0b10-c8cf-450c-bfd3-bcb0528ec330", "name": "Pacifism",
        "layout": "normal", "mana_cost": "{1}{W}", "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant creature\nEnchanted creature can't attack or block.", "keywords": ["Enchant"]
    })].into_iter().map(|card| serde_json::from_value(card).unwrap()).collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source], &cards).unwrap();
    let native = run(
        native_case(source).as_bytes(),
        "Heliod's Pilgrim",
        ExecutionPath::Native,
    );
    let recipient = run(source, "Heliod's Pilgrim", ExecutionPath::PlayerView);
    for outcome in [&native, &recipient] {
        assert_eq!(
            outcome.code,
            0,
            "{}",
            String::from_utf8_lossy(&outcome.output)
        );
    }
    assert_eq!(native.output, recipient.output);
    let observation = std::str::from_utf8(&native.output).unwrap();
    for fact in include_str!("testdata/heliods-pilgrim-search.check")
        .lines()
        .skip(1)
    {
        assert!(
            crate::player_view_retained_cost_tests::private_fact_matches(observation, fact),
            "{fact}\n{observation}"
        );
    }
}

#[test]
fn printed_solemn_death_draw_matches_both_recipients() {
    use crate::ExecutionPath;
    let source = include_bytes!("testdata/solemn-death-draw.mtg");
    let card = serde_json::from_value(serde_json::json!({
        "oracle_id": "00c0543c-2a1f-4425-8283-4062d74a1637", "name": "Solemn Simulacrum",
        "layout": "normal", "mana_cost": "{4}", "type_line": "Artifact Creature — Golem",
        "oracle_text": "When this creature enters, you may search your library for a basic land card, put that card onto the battlefield tapped, then shuffle.\nWhen this creature dies, you may draw a card.",
        "power": "2", "toughness": "2", "keywords": []
    })).unwrap();
    let murder = serde_json::from_value(serde_json::json!({
        "oracle_id": "938b4e2c-88d9-4637-bc00-e228920c9a78", "name": "Murder",
        "layout": "normal", "mana_cost": "{1}{B}{B}", "type_line": "Instant",
        "oracle_text": "Destroy target creature.", "keywords": []
    }))
    .unwrap();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source], &[card, murder])
            .unwrap();
    let native = run(
        native_case(source).as_bytes(),
        "Solemn death draw",
        ExecutionPath::Native,
    );
    let recipient = run(source, "Solemn death draw", ExecutionPath::PlayerView);
    for outcome in [&native, &recipient] {
        assert_eq!(
            outcome.code,
            0,
            "{}",
            String::from_utf8_lossy(&outcome.output)
        );
    }
    assert_eq!(native.output, recipient.output);
    let observation = std::str::from_utf8(&native.output).unwrap();
    for fact in include_str!("testdata/solemn-death-draw.check")
        .lines()
        .skip(1)
    {
        assert!(
            crate::player_view_retained_cost_tests::private_fact_matches(observation, fact),
            "{fact}\n{observation}"
        );
    }
}

#[test]
fn printed_counter_static_selectors_match_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "Sapphire Drake",
            include_bytes!("../../../compliance/cases/sets/GTC/sapphire-drake.mtg"),
            include_str!("../../../compliance/cases/sets/GTC/sapphire-drake.check"),
        ),
        (
            "Crowned Ceratok",
            include_bytes!("../../../compliance/cases/sets/GTC/crowned-ceratok.mtg"),
            include_str!("../../../compliance/cases/sets/GTC/crowned-ceratok.check"),
        ),
    ]);
}

#[test]
fn printed_loam_larva_search_top_matches_both_recipients() {
    use crate::ExecutionPath;
    let source = include_bytes!("testdata/loam-larva-search-top.mtg");
    let card = serde_json::from_value(serde_json::json!({
        "oracle_id":"528a19d7-ee79-45a5-b27f-e0bff4213193", "name":"Loam Larva",
        "layout":"normal", "mana_cost":"{1}{G}", "type_line":"Creature — Insect",
        "oracle_text":"When this creature enters, you may search your library for a basic land card, reveal it, then shuffle and put that card on top.",
        "power":"1", "toughness":"3", "keywords":[]
    })).unwrap();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source], &[card]).unwrap();
    let native = run(
        native_case(source).as_bytes(),
        "Loam Larva",
        ExecutionPath::Native,
    );
    let recipient = run(source, "Loam Larva", ExecutionPath::PlayerView);
    for outcome in [&native, &recipient] {
        assert_eq!(
            outcome.code,
            0,
            "{}",
            String::from_utf8_lossy(&outcome.output)
        );
    }
    assert_eq!(native.output, recipient.output);
    let observation = std::str::from_utf8(&native.output).unwrap();
    for fact in include_str!("testdata/loam-larva-search-top.check")
        .lines()
        .skip(1)
    {
        assert!(
            crate::player_view_retained_cost_tests::private_fact_matches(observation, fact),
            "{fact}\n{observation}"
        );
    }
}

#[test]
fn printed_forerunner_secondary_triggers_match_both_recipients() {
    use crate::ExecutionPath;
    let fixtures: &[(&str, &[u8], &str)] = &[
        (
            "Coalition",
            include_bytes!("testdata/forerunner-coalition-secondary.mtg"),
            include_str!("testdata/forerunner-coalition-secondary.check"),
        ),
        (
            "Empire",
            include_bytes!("testdata/forerunner-empire-secondary.mtg"),
            include_str!("testdata/forerunner-empire-secondary.check"),
        ),
        (
            "Legion",
            include_bytes!("testdata/forerunner-legion-secondary.mtg"),
            include_str!("testdata/forerunner-legion-secondary.check"),
        ),
    ];
    let sources = fixtures
        .iter()
        .map(|(_, source, _)| *source)
        .collect::<Vec<_>>();
    let cards = [
        serde_json::json!({"oracle_id":"d6458cf6-eb1f-448b-8205-1b5d887ff2bf","name":"Forerunner of the Coalition","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Human Pirate","oracle_text":"When this creature enters, you may search your library for a Pirate card, reveal it, then shuffle and put that card on top.\nWhenever another Pirate you control enters, each opponent loses 1 life.","power":"2","toughness":"2","keywords":[]}),
        serde_json::json!({"oracle_id":"113c3024-c3bd-4c3a-8c08-3828646d9ca2","name":"Forerunner of the Empire","layout":"normal","mana_cost":"{3}{R}","type_line":"Creature — Human Soldier","oracle_text":"When this creature enters, you may search your library for a Dinosaur card, reveal it, then shuffle and put that card on top.\nWhenever a Dinosaur you control enters, you may have this creature deal 1 damage to each creature.","power":"1","toughness":"3","keywords":[]}),
        serde_json::json!({"oracle_id":"439537ca-53c1-47cb-9174-5872c3c46288","name":"Forerunner of the Legion","layout":"normal","mana_cost":"{2}{W}","type_line":"Creature — Vampire Knight","oracle_text":"When this creature enters, you may search your library for a Vampire card, reveal it, then shuffle and put that card on top.\nWhenever another Vampire you control enters, target creature gets +1/+1 until end of turn.","power":"2","toughness":"2","keywords":[]}),
        serde_json::json!({"oracle_id":"343ecf2f-0bbc-4840-8fb3-f5f61b26e76f","name":"Swab Goblin","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Goblin Pirate","oracle_text":"","power":"2","toughness":"2","keywords":[]}),
        serde_json::json!({"oracle_id":"2da32ec3-f42f-4edc-b5b3-e5f39fcf370c","name":"Orazca Frillback","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Dinosaur","oracle_text":"","power":"4","toughness":"2","keywords":[]}),
        serde_json::json!({"oracle_id":"b288c863-5377-473d-a628-bb199993a29c","name":"Queen's Bay Soldier","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Vampire Soldier","oracle_text":"","power":"2","toughness":"2","keywords":[]}),
    ].into_iter().map(|card| serde_json::from_value(card).unwrap()).collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &cards).unwrap();
    for &(name, source, checks) in fixtures {
        let native = run(native_case(source).as_bytes(), name, ExecutionPath::Native);
        let recipient = run(source, name, ExecutionPath::PlayerView);
        for outcome in [&native, &recipient] {
            assert_eq!(
                outcome.code,
                0,
                "{name}: {}",
                String::from_utf8_lossy(&outcome.output)
            );
        }
        assert_eq!(native.output, recipient.output, "{name}");
        let observation = std::str::from_utf8(&native.output).unwrap();
        for fact in checks.lines().skip(1) {
            assert!(
                crate::player_view_retained_cost_tests::private_fact_matches(observation, fact),
                "{name}: {fact}\n{observation}"
            );
        }
    }
}

#[test]
fn printed_counter_filtered_draw_matches_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "Armorcraft Judge",
        include_bytes!("../../../compliance/cases/sets/KLD/armorcraft-judge.mtg"),
        include_str!("../../../compliance/cases/sets/KLD/armorcraft-judge.check"),
    )]);
}
