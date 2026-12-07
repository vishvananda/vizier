//! Madness is lowered from Oracle alongside the spell or creature's other text.
use crate::{ReminderPolicy, RulesTextRenderer};

pub(super) fn mana_madness_retains_spell_effects_and_creature_keywords() {
    let ruleset = crate::default_ruleset().unwrap();
    for (text, types, stats) in [
        ("Draw a card.\nMadness {U}", "Instant", false),
        ("Counter target spell.\nMadness {3}{U}", "Instant", false),
        ("Flying, haste\nMadness {B}", "Creature — Imp", true),
        ("Trample\nMadness {2}{R}", "Creature — Wurm", true),
        ("Madness {0}", "Creature — Wurm", true),
        ("Madness {X}{B}", "Creature — Wurm", true),
    ] {
        let mut source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000007237",
            "name": "Generic Madness Subject", "layout": "normal",
            "mana_cost": "{5}", "type_line": types, "oracle_text": text,
            "keywords": if text.starts_with("Flying") { vec!["Flying", "Haste", "Madness"] }
                else if text.starts_with("Trample") { vec!["Trample", "Madness"] }
                else { vec!["Madness"] },
        });
        if stats {
            source["power"] = "2".into();
            source["toughness"] = "2".into();
        }
        let source = source.to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
        assert!(compiled.coverage.diagnostics.is_empty(), "{text}");
        assert!(compiled.card.faces[0].madness_cost.is_some());
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let card = &loaded.catalog.cards[0];
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(card.id)
            .plain_text(&loaded.catalog)
            .unwrap();
        for clause in text.split('\n').flat_map(|line| line.split(", ")) {
            assert!(
                rendered.to_lowercase().contains(&clause.to_lowercase()),
                "{rendered}"
            );
        }
        assert!(loaded.catalog.faces[0].madness_cost.is_some());
    }
}

pub(super) fn duplicate_madness_costs_are_rejected_instead_of_silently_replaced() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007238","name":"Generic Ambiguous Madness","layout":"normal","mana_cost":"{5}","type_line":"Creature","power":"2","toughness":"2","oracle_text":"Madness {U}\nMadness {B}"}"#;
    assert!(crate::compile_json_line(source, &crate::default_ruleset().unwrap()).is_err());
}
