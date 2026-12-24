//! A static self-modifier may follow its source through combat (rule 508.1k).
use super::CompilePath;

fn source(text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f8a1", "name":"Attack Guard",
        "layout":"normal", "mana_cost":"{1}", "type_line":"Creature — Human",
        "power":"2", "toughness":"2", "oracle_text":text,
    }))
    .unwrap()
}

#[test]
fn source_attacking_is_bound_to_the_static_selector() {
    for text in [
        "This creature gets +1/+0 as long as it's attacking.",
        "This creature has first strike as long as it's attacking.",
    ] {
        let ruleset = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source(text), &ruleset);
        assert_eq!(path, CompilePath::Node, "{text}");
        let mut node = result.unwrap();
        let selector = node.abilities[0].static_selector.as_ref().unwrap();
        assert!(selector.attacking);
        assert_eq!(
            selector.object_relation,
            crate::StaticObjectRelation::Source
        );
        crate::draft_evidence(std::slice::from_ref(&node)).unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node.clone()], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let before = node.abilities[0].evidence_hash();
        node.abilities[0]
            .static_selector
            .as_mut()
            .unwrap()
            .attacking = false;
        assert_ne!(before, node.abilities[0].evidence_hash());
        assert!(crate::draft_evidence(&[node]).is_err());
    }
}

#[test]
fn group_and_negated_attacking_conditions_remain_refused() {
    for text in [
        "As long as this creature is attacking, other creatures you control get +1/+1.",
        "This creature gets +1/+1 as long as it isn't attacking.",
    ] {
        let ruleset = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (_, result) = compiler.compile_with_path(&source(text), &ruleset);
        assert!(result.is_err(), "{text}");
    }
}
