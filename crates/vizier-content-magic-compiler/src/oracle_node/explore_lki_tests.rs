//! Explore reads its source's information even after it leaves (rule 113.7a).
use super::CompilePath;

#[test]
fn source_explore_is_an_information_reference_not_a_live_target() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000f851","name":"Last Explorer","layout":"normal","mana_cost":"{0}","type_line":"Creature — Merfolk Scout","power":"1","toughness":"2","oracle_text":"When this creature enters, it explores.","keywords":["Explore"]}"#).unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.spec.targets.is_empty());
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::Explore,
            ..
        }
    )));
    assert!(!ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ValidateTarget {
            target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
            ..
        }
    )));
    crate::compile_catalog(
        &ruleset,
        vec![card],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
}
