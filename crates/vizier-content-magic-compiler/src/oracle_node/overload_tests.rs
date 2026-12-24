//! The two overload forms retain their separate programs and targets.
use super::CompilePath;

fn source(text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"02d998a6-0afd-4be1-a209-05618fcc43ea", "name":"Mizzium Skin",
        "layout":"normal", "mana_cost":"{U}", "type_line":"Instant",
        "oracle_text":text, "keywords":["Overload"]
    }))
    .unwrap()
}

#[test]
fn overload_emits_separate_target_and_set_modes() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = source(
        "Target creature you control gets +0/+1 and gains hexproof until end of turn.\nOverload {1}{U}",
    );
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let actual = result.unwrap();
    let ability = &actual.abilities[0];
    let choice = ability.spec.mode_choice.as_ref().unwrap();
    assert!(choice.extension.overload.is_some());
    assert_eq!(choice.modes.len(), 2);
    assert_eq!(choice.modes[0].targets.len(), 1);
    assert!(choice.modes[1].targets.is_empty());
    assert_ne!(ability.modes[0].program, ability.modes[1].program);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&actual)).unwrap();
    let catalog = crate::build_catalog(vec![actual], &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        card.oracle_text.unwrap()
    );
}

#[test]
fn overload_destroy_retains_target_and_untargeted_programs() {
    use vizier_rules::{ActionKind, Operation};
    let card: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"b01d61cc-9844-4191-86a0-f2db6d42d6e5", "name":"Damn",
        "layout":"normal", "mana_cost":"{B}{B}", "type_line":"Sorcery",
        "oracle_text":"Destroy target creature. A creature destroyed this way can't be regenerated.\nOverload {2}{W}{W}",
        "keywords":["Overload"]
    })).unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    let ability = &compiled.abilities[0];
    let modes = ability.spec.mode_choice.as_ref().unwrap();
    assert!(modes.extension.overload.is_some());
    assert_eq!(modes.modes[0].targets.len(), 1);
    assert!(modes.modes[1].targets.is_empty());
    assert_eq!(ability.modes.len(), 2);
    for (mode, kind) in ability
        .modes
        .iter()
        .zip([ActionKind::DestroyObject, ActionKind::DestroyObjects])
    {
        assert!(
            mode.program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ConstBool { value: false, .. }))
        );
        assert!(mode.program.operations.iter().any(
            |op| matches!(op, Operation::ApplyAction { kind: actual, .. } if *actual == kind)
        ));
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    crate::build_catalog(vec![compiled], &linked).unwrap();
}
