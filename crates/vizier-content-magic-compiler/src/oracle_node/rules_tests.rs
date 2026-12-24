//! Continuous programs for player rules.

fn source(type_line: &str, text: &str) -> crate::CardSource {
    let mut card = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f401",
        "name": "Rules Probe",
        "layout": "normal",
        "mana_cost": "{2}{G}",
        "type_line": type_line,
        "oracle_text": text,
    });
    if type_line.contains("Creature") {
        card["power"] = "2".into();
        card["toughness"] = "2".into();
    }
    serde_json::from_value(card).expect("card source")
}

/// Rules about the controller or every player: hand size, land plays, the
/// draw step, hexproof and life gain.
#[test]
fn player_rules_link_one_continuous_program() {
    for text in [
        "You have no maximum hand size.",
        "You may play an additional land on each of your turns.",
        "Skip your draw step.",
        "You have hexproof.",
        "Players can't gain life.",
        "Your opponents can't gain life.",
    ] {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let node = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile(&source("Enchantment", text), &ruleset)
            .unwrap();
        let catalog = crate::compile_catalog(
            &ruleset,
            vec![node],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .expect("admitted catalog")
        .catalog;
        assert_eq!(catalog.abilities[0].programs.continuous.len(), 1, "{text}");
    }
}
