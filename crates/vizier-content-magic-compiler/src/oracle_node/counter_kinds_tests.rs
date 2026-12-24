//! Counter kinds by name. A counter with a rule that the engine runs, or with
//! no rule, lowers. A counter with a rule that the engine does not run is
//! refused (CR 122.1).
use crate::oracle_node::CompilePath;

fn source(type_line: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c122",
        "name": "Counter Kind Witness", "layout": "normal",
        "mana_cost": "{2}", "type_line": type_line, "oracle_text": text,
        "power": "1", "toughness": "1"
    }))
    .unwrap()
}

#[test]
fn counters_with_a_known_rule_or_none_compile() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (type_line, text) in [
        (
            "Creature — Rhino",
            "This creature enters with a shield counter on it.",
        ),
        ("Instant", "Put a shield counter on target creature."),
        ("Instant", "Put a finality counter on target creature."),
        ("Instant", "Put a shadow counter on target creature."),
        ("Instant", "Put a haste counter on target creature."),
        ("Instant", "Put an acorn counter on target creature."),
        ("Sorcery", "Target player gets two rad counters."),
        ("Sorcery", "Each player gets a rad counter."),
    ] {
        let card = source(type_line, text);
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&card)
        );
        let card = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn counters_with_a_rule_that_does_not_run_are_refused() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (type_line, text) in [
        ("Instant", "Put a decayed counter on target creature."),
        ("Instant", "Put an exalted counter on target creature."),
        ("Instant", "Put a hone counter on target artifact."),
    ] {
        let card = source(type_line, text);
        let (_, result) = compiler.compile_with_path(&card, &rules);
        assert!(result.is_err(), "{text}");
    }
}
