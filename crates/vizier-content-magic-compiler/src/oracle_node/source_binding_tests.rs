//! The source remains distinct from chosen activation costs (rules 602.2b and 611.2c).
use super::CompilePath;

#[test]
fn other_orcs_bind_the_source_information_reference() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000f861","name":"General Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Orc Warrior","power":"2","toughness":"2","oracle_text":"{T}, Sacrifice another Orc or Goblin: Other Orc creatures get +1/+1 until end of turn."}"#).unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    let capture = program
        .captures
        .iter()
        .find(|capture| capture.kind == vizier_rules::CaptureKind::SourceAtCreation)
        .expect("source binding");
    let value = program
        .operations
        .iter()
        .find_map(|operation| {
            if let vizier_rules::Operation::Capture { capture_tag, value } = operation
                && *capture_tag == capture.tag
            {
                Some(*value)
            } else {
                None
            }
        })
        .expect("source capture");
    assert!(program.parameters.contains(&value));
    assert_eq!(value.value_type, vizier_rules::ValueType::Object);
    crate::compile_catalog(
        &ruleset,
        vec![card],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
}
