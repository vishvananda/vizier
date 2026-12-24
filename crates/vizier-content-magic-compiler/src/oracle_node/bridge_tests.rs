//! Printed mechanics retain their programs and linked definitions without effect bridges.
use crate::oracle_node::CompilePath;

#[test]
fn printed_mechanics_admit_with_linked_definitions() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    for (line, mechanic) in [
        (
            r#"{"oracle_id":"0d6fccd5-ec14-4da6-972e-b2f5502818a4","name":"Trapjaw Kelpie","layout":"normal","mana_cost":"{4}{G/U}{G/U}","type_line":"Creature — Beast","oracle_text":"Flash\nPersist (When this creature dies, if it had no -1/-1 counters on it, return it to the battlefield under its owner's control with a -1/-1 counter on it.)","power":"3","toughness":"3","keywords":["Persist","Flash"]}"#,
            "keyword.persist",
        ),
        (
            r#"{"oracle_id":"007161cb-a44b-4443-a53a-dfaacc6cfb86","name":"Carnage Wurm","layout":"normal","mana_cost":"{6}{G}","type_line":"Creature — Wurm","oracle_text":"Bloodthirst 3 (If an opponent was dealt damage this turn, this creature enters with three +1/+1 counters on it.)\nTrample (This creature can deal excess combat damage to the player or planeswalker it's attacking.)","power":"6","toughness":"6","keywords":["Bloodthirst","Trample"]}"#,
            "bloodthirst.entry_counters",
        ),
        (
            r#"{"oracle_id":"1d9b94af-3bfa-4257-8347-675468f0b0e5","name":"Shenanigans","layout":"normal","mana_cost":"{1}{R}","type_line":"Sorcery","oracle_text":"Destroy target artifact.\nDredge 1 (If you would draw a card, you may mill a card instead. If you do, return this card from your graveyard to your hand.)","keywords":["Dredge","Mill"]}"#,
            "dredge.draw_replacement",
        ),
        (
            r#"{"oracle_id":"1782bfd7-7d8f-4ed2-9d45-ba9adb41e996","name":"Visionary Augmenter","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Creature — Dwarf Artificer","oracle_text":"Fabricate 2 (When this creature enters, put two +1/+1 counters on it or create two 1/1 colorless Servo artifact creature tokens.)","power":"2","toughness":"1","keywords":["Fabricate"]}"#,
            "keyword.fabricate",
        ),
    ] {
        let source: crate::CardSource = serde_json::from_str(line).unwrap();
        let (path, card) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{}", source.name);
        let card = card.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|a| a.mechanic_id == mechanic)
            .unwrap();
        assert!(ability.spec.effects.is_empty(), "{}", source.name);
        crate::compile_catalog(
            &ruleset,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap();
    }
}

/// Mill is a keyword action (rule 701.17), so the source metadata proves
/// nothing about it. Dredge is a keyword ability (rule 702.52) and needs a
/// node that carries it.
#[test]
fn mill_metadata_adds_nothing_and_dredge_metadata_needs_dredge() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000f701","name":"False Mill","layout":"normal","mana_cost":"{1}","type_line":"Sorcery","oracle_text":"You gain 1 life.","keywords":["Mill"]}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = compiler.compile(&source, &rules).unwrap();
    assert!(card.card.keywords.is_empty(), "{:?}", card.card.keywords);
    let mut plain = source.clone();
    plain.keywords.clear();
    let plain = compiler.compile(&plain, &rules).unwrap();
    assert_eq!(card.abilities.len(), 1);
    assert_eq!(plain.abilities.len(), 1);
    assert_eq!(card.abilities[0].program, plain.abilities[0].program);

    // A card with an instruction or a cost that mills keeps the word.
    for text in [
        "Target player mills two cards.",
        "Draw a card. Mill a card.",
    ] {
        let mut milling = source.clone();
        milling.oracle_text = Some(text.to_owned());
        let milling = compiler.compile(&milling, &rules).unwrap();
        assert_eq!(milling.card.keywords, ["Mill"], "{text}");
    }

    let mut dredge = source;
    dredge.keywords = vec!["Dredge".to_owned()];
    assert!(compiler.compile(&dredge, &rules).is_err());
}

#[test]
fn modular_optional_resolution_is_a_hashed_catalog_fact() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000f702","name":"Modular Probe","layout":"normal","mana_cost":"{2}","type_line":"Artifact Creature — Construct","power":"0","toughness":"0","oracle_text":"Modular 2","keywords":["Modular"]}"#).unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let mut card = result.unwrap();
    let trigger = card
        .abilities
        .iter_mut()
        .find(|a| a.spec.trigger.is_some())
        .unwrap();
    assert!(trigger.spec.effects.is_empty());
    assert!(trigger.trigger_optional);
    let before = trigger.evidence_hash();
    trigger.trigger_optional = false;
    assert_ne!(before, trigger.evidence_hash());
    trigger.trigger_optional = true;
    let catalog = crate::compile_catalog(
        &ruleset,
        vec![card],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap()
    .catalog;
    let trigger = catalog
        .abilities
        .iter()
        .find(|a| a.trigger.is_some())
        .unwrap();
    assert!(
        trigger
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
    );
}
