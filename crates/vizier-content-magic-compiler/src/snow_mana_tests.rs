use crate::*;

const SOURCE: &str = include_str!("../../../fixtures/cards/sets/ICE/candidates.jsonl");
const NAMES: [&str; 8] = [
    "Snow-Covered Plains",
    "Snow-Covered Island",
    "Snow-Covered Swamp",
    "Snow-Covered Mountain",
    "Snow-Covered Forest",
    "Centaur Archer",
    "Minion of Tevesh Szat",
    "Folk of the Pines",
];

fn sources() -> Vec<serde_json::Value> {
    NAMES
        .iter()
        .map(|name| {
            SOURCE
                .lines()
                .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
                .find(|row| row["name"] == *name)
                .expect("canonical source row")
        })
        .collect()
}

#[test]
fn all_eight_canonical_packets_compile_completely() {
    let rules = default_ruleset().unwrap();
    for source in sources() {
        let card = crate::compile_oracle_fixture(&source.to_string(), &rules).unwrap();
        let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card], &linked).unwrap();
        assert_eq!(catalog.cards.len(), 1);
        assert_eq!(
            catalog.abilities.len(),
            if source["name"] == "Minion of Tevesh Szat" {
                2
            } else {
                1
            }
        );
        for program in &catalog.programs {
            linked.verify(program).unwrap();
        }
    }
}

#[test]
fn generic_snow_sources_compile_without_identity() {
    let rules = default_ruleset().unwrap();
    for (index, mut source) in sources().into_iter().enumerate() {
        let original = crate::compile_oracle_fixture(&source.to_string(), &rules).unwrap();
        source["name"] = format!("Generic Rules Witness {index}").into();
        source["oracle_id"] = format!("00000000-0000-4000-8000-{index:012}").into();
        let renamed = crate::compile_oracle_fixture(&source.to_string(), &rules).unwrap();
        assert_eq!(
            original
                .abilities
                .iter()
                .map(|a| (&a.spec, &a.program))
                .collect::<Vec<_>>(),
            renamed
                .abilities
                .iter()
                .map(|a| (&a.spec, &a.program))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn all_eight_oracle_artifact_roundtrips() {
    let rules = default_ruleset().unwrap();
    for source in sources() {
        let line = source.to_string();
        let original = crate::compile_oracle_fixture(&line, &rules).unwrap();
        let evidence = draft_evidence(std::slice::from_ref(&original)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&line, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        assert_eq!(
            crate::compile_oracle_fixture_artifact(&line, &evidence).unwrap(),
            bytes
        );
        let text = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .unwrap();
        let keywords = original.card.keywords.as_slice();
        assert_eq!(
            crate::normalize_oracle_for_comparison(&text, keywords).unwrap(),
            crate::normalize_oracle_for_comparison(
                source["oracle_text"].as_str().unwrap(),
                keywords
            )
            .unwrap()
        );
        let linked = ruleset_for_cards(&rules, std::slice::from_ref(&original)).unwrap();
        let catalog = build_catalog(vec![original], &linked).unwrap();
        assert_eq!(catalog.faces, loaded.catalog.faces);
        assert_eq!(catalog.programs, loaded.catalog.programs);
    }
}
