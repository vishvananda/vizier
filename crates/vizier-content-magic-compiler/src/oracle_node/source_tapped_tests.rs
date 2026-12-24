//! A group modifier tracks its source's tap state (rules 611.3 and 613.1).
use super::CompilePath;

fn source(name: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f871", "name":name,
        "layout":"normal", "mana_cost":"{2}{W}", "type_line":"Creature — Human Knight",
        "power":"1", "toughness":"2", "oracle_text":text,
    }))
    .unwrap()
}

#[test]
fn group_condition_keeps_the_catalog_selector() {
    let source = source(
        "Condition Probe",
        "As long as this creature is untapped, green creatures you control get +1/+1.",
    );
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    let selector = node.abilities[0].static_selector.as_ref().unwrap();
    assert_eq!(selector.source_tapped, Some(false));
    assert_eq!(selector.tapped, None);
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn changing_the_source_tap_guard_invalidates_evidence() {
    let source = source(
        "Condition Probe",
        "As long as this creature is untapped, noncreature artifacts have shroud.",
    );
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let mut card = result.unwrap();
    crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
    let ability = &mut card.abilities[0];
    let before = ability.evidence_hash();
    ability.static_selector.as_mut().unwrap().source_tapped = Some(true);
    assert_ne!(before, ability.evidence_hash());
    assert!(crate::draft_evidence(&[card]).is_err());
}

#[test]
fn a_guarded_player_rule_keeps_its_condition() {
    let source = source(
        "Guarded Player Rule",
        "As long as you control another Elf, you may play an additional land on each of your turns.",
    );
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(catalog.abilities.len(), 1);
    let ability = catalog.abilities.iter().next().unwrap();
    assert!(ability.programs.condition.is_some());
    assert_eq!(ability.programs.continuous.len(), 1);
}

#[test]
fn activated_modifier_uses_the_sources_current_tap_interval() {
    let text = "{2}, {T}: Target creature gets +1/+1 for as long as this artifact remains tapped.";
    let source = super::tests::probe_source("Artifact", text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let card = card.unwrap();
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::ConstDuration {
                    value: vizier_rules::DurationKind::WhileSourceRemainsTapped,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}
