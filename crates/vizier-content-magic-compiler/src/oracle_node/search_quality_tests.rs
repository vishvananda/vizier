//! One-card subtype searches retain the existing resolution choice.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};

fn source(type_line: &str, oracle_text: &str) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f101",
        "name": "Search Probe", "layout": "normal", "mana_cost": "{1}",
        "type_line": type_line, "oracle_text": oracle_text, "keywords": [],
        "power": "1", "toughness": "1"
    }))
    .unwrap()
}

#[test]
fn optional_creature_subtype_search_has_optional_resolution() {
    let ruleset = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for subtype in ["Goblin", "Myr", "Aurochs", "Assembly-Worker"] {
        let article = if subtype.starts_with('A') { "an" } else { "a" };
        let text = format!(
            "When this creature enters, you may search your library for {article} {subtype} card, reveal it, put it into your hand, then shuffle."
        );
        let card = source("Creature — Human", &text);
        let (path, node) = compiler.compile_with_path(&card, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let node = node.unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        assert!(
            catalog.abilities[0]
                .traits
                .contains(&crate::AbilityTrait::OptionalResolution),
            "{text}"
        );
    }
}

#[test]
fn activated_permanent_search_keeps_the_subtype_and_mana_bound() {
    let rules = default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    for quality in [
        "a Goblin permanent card",
        "a Rebel permanent card with mana value 5 or less",
        "a Mercenary permanent card with mana value 1 or less",
    ] {
        let text = format!(
            "{{4}}, {{T}}: Search your library for {quality}, put it onto the battlefield, then shuffle."
        );
        let card = source("Creature — Human", &text);
        let (path, node) = grammar.compile_with_path(&card, &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let node = node.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn sacrifice_cost_and_bounded_search_have_separate_inputs() {
    use vizier_rules::{ActionKind, Operation, SelectorKind};

    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let card = source(
        "Creature — Human",
        "{T}, Sacrifice a land: Search your library for a Mercenary permanent card with mana value 2 or less, put it onto the battlefield, then shuffle.",
    );
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.spec.activation.as_ref().unwrap().taps_source);
    assert!(matches!(
        ability.spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Sacrifice(crate::TargetSpecPredicate::PermanentTypes(types))]
            if types == &[crate::PermanentType::Land]
    ));
    let operations = &ability.program.operations;
    assert!(
        operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value, .. }
        if *value == i64::from(vizier_content_magic::RegionCardType::PERMANENT_MASK)))
    );
    assert!(
        operations
            .iter()
            .any(|op| matches!(op, Operation::ConstSubtype { value, .. }
        if value == "Mercenary"))
    );
    for selector in [
        SelectorKind::ObjectsInRegionByCardType,
        SelectorKind::ObjectsInSetWithSubtype,
        SelectorKind::ObjectsInSetByManaValue,
    ] {
        assert!(
            operations
                .iter()
                .any(|op| matches!(op, Operation::Select { selector: actual, .. }
            if *actual == selector))
        );
    }
    assert!(operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::BindLibrarySelection,
            ..
        }
    )));
    assert!(operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn multi_card_and_unrevealed_subtype_searches_remain_refused() {
    for text in [
        "When this creature enters, you may search your library for up to two Goblin cards, reveal them, put them into your hand, then shuffle.",
        "When this creature enters, you may search your library for a Goblin card, put it into your hand, then shuffle.",
    ] {
        let audit = super::tests::audit("Creature — Human", text);
        assert!(audit.iter().any(|ability| !ability.admitted()), "{text}");
    }
}

#[test]
fn optional_search_typed_quality_preserves_conjunction_and_alternatives() {
    use oracle_ir_grammar::model::ir::ObjectFilter;
    use vizier_content_magic::{Supertype, bound_library_search::SubtypeFilter};
    let filter: ObjectFilter = serde_json::from_value(serde_json::json!({
        "kind": "AllOf", "args": [
            {"kind": "Supertype", "args": "Basic"},
            {"kind": "AnyOf", "args": [
                {"kind": "Subtype", "args": "Forest"},
                {"kind": "Subtype", "args": "Island"}
            ]}
        ]
    }))
    .unwrap();
    let result = super::search_quality::bind(&filter, 1, true).unwrap();
    assert_eq!(result.supertype, Some(Supertype::Basic));
    assert_eq!(
        result.subtypes,
        Some(SubtypeFilter::AnyOf(vec!["Forest".into(), "Island".into()]))
    );
    assert_eq!(result.maximum, 1);
    assert!(!result.policy.require_count);
}

#[test]
fn optional_entry_graveyard_search_binds_private_choice() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "When this creature enters, you may search your library for a creature card, put that card into your graveyard, then shuffle.";
    let card = source("Creature — Zombie", text);
    let (path, node) = compiler.compile_with_path(&card, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        super::tests::audit("Creature — Zombie", text)
    );
    let node = node.unwrap();
    let program = format!("{:?}", node.abilities[0].program);
    assert!(
        program.contains("BindLibrarySelection")
            && program.contains("Graveyard")
            && program.contains("ShuffleLibrary"),
        "{program}"
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    assert!(
        catalog.abilities[0]
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
    );
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn optional_entry_basic_subtype_union_uses_bound_selection() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "When this creature enters, you may search your library for a basic Forest or Island card, put it onto the battlefield, then shuffle.";
    let card = source("Creature — Beast", text);
    let (path, node) = compiler.compile_with_path(&card, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        super::tests::audit("Creature — Beast", text)
    );
    let node = node.unwrap();
    let program = format!("{:?}", node.abilities[0].program);
    assert!(
        program.contains("BindLibrarySelection")
            && program.contains("Forest")
            && program.contains("Island")
            && program.contains("Battlefield")
            && program.contains("ShuffleLibrary"),
        "{program}"
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    assert!(
        catalog.abilities[0]
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
    );
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
