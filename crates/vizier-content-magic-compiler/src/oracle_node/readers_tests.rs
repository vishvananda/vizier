//! Catalog readers use the linked program and explicit trigger facts.

fn source(text: &str, keywords: &[&str]) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f601", "name": "Reader Probe",
        "layout": "normal", "mana_cost": "{2}", "type_line": "Creature — Human",
        "power": "2", "toughness": "2", "oracle_text": text, "keywords": keywords,
    }))
    .unwrap()
}

#[test]
fn static_program_kind_selects_the_catalog_slot_without_effect_bridges() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, keywords, replacement) in [
        ("Bloodthirst 2", vec!["Bloodthirst"], true),
        ("This creature enters tapped.", vec![], true),
        ("Toxic 1", vec!["Toxic"], false),
    ] {
        let source = source(text, &keywords);
        let mut card = compiler.compile(&source, &ruleset).unwrap();
        card.abilities[0].spec.effects.clear();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let ability = &catalog.abilities[0];
        assert_eq!(
            ability.programs.replacement.is_some(),
            replacement,
            "{text}"
        );
        assert_eq!(
            !ability.programs.continuous.is_empty(),
            !replacement,
            "{text}"
        );
    }
}

#[test]
fn static_program_with_resolution_kind_is_rejected() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut card = compiler
        .compile(&source("Bloodthirst 2", &["Bloodthirst"]), &ruleset)
        .unwrap();
    card.abilities[0].program.kind = vizier_rules::ProgramKind::Resolution;
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    assert!(matches!(
        crate::build_catalog(vec![card], &linked),
        Err(crate::CatalogError::InvalidReference)
    ));
}

#[test]
fn mechanics_bind_ordered_trigger_captures_without_effect_inference() {
    use crate::TriggerCapture::{PriorSpellsCastThisTurn, ZoneChangeSuccessor};
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, keyword, expected) in [
        ("Persist", "Persist", vec![ZoneChangeSuccessor]),
        ("Undying", "Undying", vec![ZoneChangeSuccessor]),
        ("Modular 2", "Modular", vec![]),
        ("Fading 3", "Fading", vec![]),
        ("Storm", "Storm", vec![PriorSpellsCastThisTurn]),
    ] {
        let mut input = source(text, &[keyword]);
        if text == "Storm" {
            input.type_line = Some("Instant".to_owned());
            input.power = None;
            input.toughness = None;
        }
        let card = compiler.compile(&input, &ruleset).unwrap();
        let node_trigger = card
            .abilities
            .iter()
            .find(|ability| ability.spec.trigger.is_some())
            .unwrap();
        assert_eq!(
            node_trigger.trigger_captures.as_ref(),
            Some(&expected),
            "{text}"
        );
        let catalog = |card: crate::CompiledCard| {
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            crate::build_catalog(vec![card], &linked).unwrap()
        };
        crate::compile_catalog(
            &ruleset,
            vec![card.clone()],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap();
        let mut without_bridges = card;
        for ability in &mut without_bridges.abilities {
            if ability.spec.trigger.is_some() {
                ability.spec.effects.clear();
            }
        }
        let node = catalog(without_bridges);
        assert_eq!(
            node.abilities
                .iter()
                .find_map(|a| a.trigger.as_ref())
                .unwrap()
                .captures,
            expected,
            "{text}"
        );
    }
}

#[test]
fn catalog_admission_rejects_a_capture_for_the_wrong_event() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut card = compiler
        .compile(&source("Undying", &["Undying"]), &ruleset)
        .unwrap();
    let trigger = card
        .abilities
        .iter_mut()
        .find(|ability| ability.spec.trigger.is_some())
        .unwrap();
    trigger.trigger_captures = Some(vec![crate::TriggerCapture::PriorSpellsCastThisTurn]);
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let result = vizier_content_magic::validate_catalog(&catalog, &linked);
    assert!(
        result.is_err(),
        "wrong event capture was admitted: {result:?}"
    );
}

#[test]
fn explicit_capture_facts_are_bound_by_evidence() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut card = compiler
        .compile(&source("Undying", &["Undying"]), &ruleset)
        .unwrap();
    let ability = card
        .abilities
        .iter_mut()
        .find(|ability| ability.spec.trigger.is_some())
        .unwrap();
    let original = ability.evidence_hash();
    ability.trigger_captures = Some(vec![]);
    let empty = ability.evidence_hash();
    ability.trigger_captures = Some(vec![crate::TriggerCapture::PriorSpellsCastThisTurn]);
    let changed = ability.evidence_hash();
    ability.trigger_captures = None;
    let absent = ability.evidence_hash();
    assert_ne!(original, empty);
    assert_ne!(original, changed);
    assert_ne!(empty, absent);
}
