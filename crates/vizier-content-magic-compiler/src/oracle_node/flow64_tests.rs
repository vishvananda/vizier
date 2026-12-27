//! Printed readings of missing actions, each with a near miss.

use super::CompilePath;

fn compiles(type_line: &str, text: &str) -> bool {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000006401", "name":"Flow Probe",
        "layout":"normal", "mana_cost":"{4}", "type_line":type_line, "keywords":[],
        "power":"1", "toughness":"1", "oracle_text":text
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    path == CompilePath::Node && result.is_ok()
}

/// The attachments of a target come off as one set (rule 701.3d).
#[test]
fn an_instruction_unattaches_the_equipment_of_its_targets() {
    assert!(compiles(
        "Instant",
        "Unattach all Equipment from target creature."
    ));
    assert!(compiles(
        "Instant",
        "Choose two target creatures. Tap those creatures, then unattach all Equipment from them."
    ));
}
