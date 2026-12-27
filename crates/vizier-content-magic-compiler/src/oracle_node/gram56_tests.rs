//! Readings of Oracle Grammar 0.33.0.

use super::CompilePath;

fn ability(type_line: &str, text: &str) -> crate::CompiledAbility {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000056",
        "name":"Node Probe","layout":"normal","mana_cost":"{2}",
        "type_line":type_line,"oracle_text":text
    }))
    .expect("card source");
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let compiled = result.unwrap();
    compiled.abilities[0].clone()
}

fn program(type_line: &str, text: &str) -> vizier_rules::Program {
    ability(type_line, text).program
}

fn granted_zones(program: &vizier_rules::Program) -> Vec<vizier_rules::PlayZone> {
    fn walk(operations: &[vizier_rules::Operation], found: &mut Vec<vizier_rules::PlayZone>) {
        for operation in operations {
            if let vizier_rules::Operation::EmitPlayPermission { permission, .. } = operation {
                found.push(permission.zone);
            } else if let vizier_rules::Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                walk(then_operations, found);
                walk(else_operations, found);
            }
        }
    }
    let mut found = Vec::new();
    walk(&program.operations, &mut found);
    found
}

#[test]
fn a_permission_for_a_milled_card_covers_exile_too() {
    let milled = program(
        "Artifact",
        "{T}: Mill a card. You may play that card this turn.",
    );
    assert_eq!(
        granted_zones(&milled),
        [vizier_rules::PlayZone::GraveyardOrExile]
    );
    // A card that was exiled has one zone.
    let exiled = program(
        "Artifact",
        "{T}: Exile the top card of your library. You may play that card this turn.",
    );
    assert_eq!(granted_zones(&exiled), [vizier_rules::PlayZone::Exile]);
}

#[test]
fn a_test_made_as_the_target_is_chosen_is_not_made_again() {
    let targets = |test: &str| {
        let text = format!(
            "{{G}}, {{T}}: Choose target opponent{test}. Create a 2/2 green Beast creature token."
        );
        format!("{:?}", ability("Creature — Human Wizard", &text).spec)
    };
    assert!(
        targets(" who controls more creatures than you do as you activate this ability")
            .contains("AtAnnouncement")
    );
    assert!(!targets("").contains("AtAnnouncement"));
}
