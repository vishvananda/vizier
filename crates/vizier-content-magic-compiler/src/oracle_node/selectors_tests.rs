//! Static contributions retain their typed affected sets (rule 613.1).
use super::CompilePath;

fn source(text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f831", "name": "Selector Probe",
        "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Elf", "power": "1", "toughness": "1", "oracle_text": text,
    })).unwrap()
}

#[test]
fn typed_selectors_have_catalog_hooks() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Creatures you control get +1/+1.",
        "Other Elf creatures you control get +1/+1 and have flying.",
        "Nonartifact creatures you control have hexproof.",
        "All lands have flying.",
        "This creature has trample as long as you control a snow land.",
    ] {
        let source = source(text);
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = result.unwrap();
        assert!(node.abilities[0].static_selector.is_some(), "{text}");
        assert!(node.abilities[0].spec.effects.is_empty(), "{text}");
        let node_rules = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let node_only = crate::build_catalog(vec![node.clone()], &node_rules).unwrap();
        vizier_content_magic::validate_catalog(&node_only, &node_rules).unwrap();
    }
}

#[test]
fn selector_is_bound_to_the_ability_evidence() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut card = compiler
        .compile(
            &source("Other Elf creatures you control get +1/+1."),
            &ruleset,
        )
        .unwrap();
    crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
    let ability = &mut card.abilities[0];
    let before = ability.evidence_hash();
    ability.static_selector.as_mut().unwrap().tapped = Some(true);
    assert_ne!(before, ability.evidence_hash());
    let selector = ability.static_selector.as_mut().unwrap();
    selector.tapped = None;
    selector.color_negated = true;
    assert_ne!(before, ability.evidence_hash());
    ability.static_selector = None;
    assert_ne!(before, ability.evidence_hash());
    assert!(crate::draft_evidence(&[card]).is_err());
}

#[test]
fn condition_is_bound_to_the_ability_evidence() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut card = compiler
        .compile(
            &source("This creature has trample as long as you control a snow land."),
            &ruleset,
        )
        .unwrap();
    crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
    let ability = &mut card.abilities[0];
    let before = ability.evidence_hash();
    assert!(ability.static_condition.take().is_some());
    assert_ne!(before, ability.evidence_hash());
    assert!(crate::draft_evidence(&[card]).is_err());
}

#[test]
fn tapped_source_does_not_erase_a_group_condition() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "As long as this creature is untapped, green creatures you control get +1/+1.",
        "As long as this creature is untapped, noncreature artifacts have shroud.",
    ] {
        let (path, result) = compiler.compile_with_path(&source(text), &ruleset);
        assert_eq!(path, CompilePath::Node, "{text}");
        let card = result.unwrap();
        let selector = card.abilities[0]
            .static_selector
            .as_ref()
            .expect("typed selector");
        assert_eq!(selector.source_tapped, Some(false), "{text}");
        assert_eq!(selector.tapped, None, "{text}");
        crate::compile_catalog(
            &ruleset,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap();
    }
}
