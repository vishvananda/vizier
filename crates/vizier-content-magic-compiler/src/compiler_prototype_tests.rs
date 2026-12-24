use crate::default_ruleset;

fn source(text: &str, layout: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000007180", "name": "Generic Prototype",
        "layout": layout, "mana_cost": "{7}", "type_line": "Artifact Creature — Construct",
        "oracle_text": text, "power": "6", "toughness": "4", "keywords": ["Prototype", "Haste"]
    })
    .to_string()
}

pub(crate) fn characteristic_sets_and_rendering_round_trip() {
    let rules = default_ruleset().unwrap();
    for cost in ["{0}", "{2}{R}", "{3}{G}{G}", "{W/U}", "{C}"] {
        let text = format!(
            "Prototype {cost} — 3/2 (You may cast this spell with different mana cost, color, and size. It keeps its abilities and types.)\nHaste"
        );
        let card = serde_json::from_str(&source(&text, "prototype")).unwrap();
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&card, &rules);
        assert_eq!(path, crate::oracle_node::CompilePath::Node, "{cost}");
        let compiled = result.unwrap();
        assert_eq!(compiled.card.faces.len(), 2);
        assert_eq!(compiled.card.faces[0].power.as_deref(), Some("6"));
        assert_eq!(compiled.card.faces[1].power.as_deref(), Some("3"));
        assert_eq!(
            compiled.card.faces[1].mana_symbols,
            crate::source::parse_mana_cost(cost).unwrap()
        );
        assert_eq!(
            compiled.card.faces[0].oracle_text,
            compiled.card.faces[1].oracle_text
        );
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let artifact =
            crate::compile_oracle_fixture_artifact(&source(&text, "prototype"), &evidence).unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        let card = &loaded.catalog.cards[0];
        let prototype = vizier_content_magic::prototype_face(&loaded.catalog, card.id).unwrap();
        assert_eq!(
            prototype.name,
            loaded.catalog.face(card.default_face).unwrap().name
        );
        assert_eq!(
            prototype.type_line,
            loaded.catalog.face(card.default_face).unwrap().type_line
        );
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(card.id)
            .plain_text(&loaded.catalog)
            .unwrap();
        assert_eq!(rendered, format!("Prototype {cost} — 3/2\nHaste"));
    }
}

pub(crate) fn malformed_or_missing_insets_are_refused() {
    let rules = default_ruleset().unwrap();
    for text in [
        "Haste",
        "Prototype {R} — 3/*\nHaste",
        "Prototype {Q} — 3/2\nHaste",
        "Prototype {R} — 3/2\nPrototype {G} — 2/3\nHaste",
        "Prototype {R} - 3/2\nHaste",
    ] {
        assert!(
            crate::compile_oracle_fixture(&source(text, "prototype"), &rules).is_err(),
            "{text}"
        );
    }
    // Inline compliance Oracle sources need no separate layout or keyword metadata.
    let mut value: serde_json::Value =
        serde_json::from_str(&source("Prototype {R} — 3/2\nHaste", "normal")).unwrap();
    value["keywords"] = serde_json::json!(["Haste"]);
    assert_eq!(
        crate::compile_oracle_fixture(&value.to_string(), &rules)
            .unwrap()
            .card
            .layout,
        crate::Layout::Prototype
    );
}
