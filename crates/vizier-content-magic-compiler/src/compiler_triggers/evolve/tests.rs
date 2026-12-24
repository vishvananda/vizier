use crate::{ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset};

pub(crate) fn assert_contract() {
    oracle_forms_compile_render_and_roundtrip();
    near_miss_metadata_does_not_supply_evolve();
}

fn source(text: &str) -> String {
    let keywords = ["Evolve", "Flying", "Reach", "Flash"]
        .into_iter()
        .filter(|word| {
            text.to_ascii_lowercase()
                .contains(&word.to_ascii_lowercase())
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e100", "name": "Generic Evolving Subject",
        "layout": "normal", "mana_cost": "{0}", "type_line": "Creature", "power": "2", "toughness": "3",
        "oracle_text": text, "keywords": keywords
    }).to_string()
}

fn oracle_forms_compile_render_and_roundtrip() {
    let rules = default_ruleset().unwrap();
    for (text, count) in [
        ("Evolve", 1),
        (
            "Evolve (Whenever a creature you control enters, if that creature has greater power or toughness than this creature, put a +1/+1 counter on this creature.)",
            1,
        ),
        ("Reach\nEvolve", 1),
        ("Flash\nEvolve", 1),
        ("Evolve\nEvolve", 2),
    ] {
        let source = source(text);
        let card = compile_json_line(&source, &rules).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        crate::catalog_ability_shapes(&loaded.catalog).unwrap();
        let catalog = &loaded.catalog;
        let evolves = catalog
            .abilities
            .iter()
            .filter(|ability| ability.trigger.is_some())
            .count();
        assert_eq!(evolves, count);
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let report = RulesTextRenderer::new(catalog, policy).render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let rendered = report.plain_text(catalog).unwrap();
            assert!(rendered.contains("Evolve"));
        }
    }
}

fn near_miss_metadata_does_not_supply_evolve() {
    let rules = default_ruleset().unwrap();
    for text in ["Evolves", "Evolve 2"] {
        assert!(compile_json_line(&source(text), &rules).is_err(), "{text}");
    }
    let mut input: serde_json::Value = serde_json::from_str(&source(
        "Whenever a creature you control enters, put a +1/+1 counter on this creature.",
    ))
    .unwrap();
    input["keywords"] = serde_json::json!(["Evolve"]);
    // An unsupported keyword claim must not turn an ordinary trigger into evolve.
    let error = compile_json_line(&input.to_string(), &rules).unwrap_err();
    assert!(
        error
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.detail == "unsupported keyword data")
    );
}
