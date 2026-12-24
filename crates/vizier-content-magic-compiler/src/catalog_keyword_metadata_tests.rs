//! Printed flags bind their card and face membership through actual recognition.
use crate::{
    CatalogRulesTextPolicy, CompiledCard, compile_catalog, compile_oracle_fixture, default_ruleset,
};
const FIXTURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/registered-keyword-metadata.jsonl"
));
fn compile(source: &str) -> CompiledCard {
    compile_oracle_fixture(source, &default_ruleset().unwrap())
        .unwrap_or_else(|error| panic!("{source}: {error:?}"))
}
fn cards() -> Vec<CompiledCard> {
    FIXTURE.lines().map(compile).collect()
}
fn catalog(input: Vec<CompiledCard>, policy: CatalogRulesTextPolicy) -> crate::CompiledCatalog {
    compile_catalog(&default_ruleset().unwrap(), input, None, policy).unwrap()
}
#[test]
fn printed_and_mixed_keyword_flags_keep_actual_origins_and_artifact_bytes() {
    let cards = cards();
    // Node lowering declares every keyword, including the colorless CDA.
    assert!(cards.iter().all(|card| card.frame_syntax.is_empty()));
    assert_eq!(cards[3].declared_keywords(), [(0, "Devoid")]);
    for card in &cards {
        let mut plain = card.clone();
        if card.abilities.is_empty() {
            plain.card.keywords.clear();
        } else {
            plain.abilities.clear();
        }
        assert!(crate::draft_evidence(&[plain.clone()]).is_err());
        crate::draft_evidence(std::slice::from_ref(card)).unwrap();
        assert!(
            compile_catalog(
                &default_ruleset().unwrap(),
                vec![plain],
                None,
                CatalogRulesTextPolicy::RequireComplete
            )
            .is_err()
        );
        catalog(vec![card.clone()], CatalogRulesTextPolicy::RequireComplete);
    }
    assert_eq!(cards[0].card.keywords, ["Flying", "Vigilance", "Haste"]);
    assert!(cards[0].abilities.is_empty());
    assert!(cards[3].card.keywords.contains(&"Devoid".to_owned()));
    assert_eq!(cards[4].abilities.len(), 1);
    let evidence = crate::draft_evidence(&cards).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(FIXTURE, &evidence).unwrap();
    assert_eq!(
        crate::encode_cardpack(&crate::load_cardpack(&bytes).unwrap()).unwrap(),
        bytes
    );
}
#[test]
fn node_keyword_admission_refuses_changed_membership_and_names() {
    let input = cards();
    let result = catalog(input.clone(), CatalogRulesTextPolicy::RequireComplete);
    assert!(
        result.catalog.cards[1]
            .keywords
            .contains(&result.catalog.registries.keywords.id_for("Flying").unwrap())
    );
    assert!(
        result.catalog.faces[1]
            .keywords
            .contains(&result.catalog.registries.keywords.id_for("Flying").unwrap())
    );
    let changed = compile(&FIXTURE.lines().nth(1).unwrap().replace("Flying", "Shroud"));
    assert!(changed.card.keywords.contains(&"Shroud".to_owned()));
    assert!(!changed.card.keywords.contains(&"Flying".to_owned()));
    let mut renamed = input[1].clone();
    renamed.card.keywords = changed.card.keywords.clone();
    assert!(crate::draft_evidence(&[renamed.clone()]).is_err());
    assert!(
        compile_catalog(
            &default_ruleset().unwrap(),
            vec![renamed],
            None,
            CatalogRulesTextPolicy::RequireComplete
        )
        .is_err()
    );
    let mut missing = input;
    missing[1].card.keywords.clear();
    assert!(crate::draft_evidence(&missing).is_err());
    assert!(
        compile_catalog(
            &default_ruleset().unwrap(),
            missing,
            None,
            CatalogRulesTextPolicy::RequireComplete
        )
        .is_err()
    );
}
#[test]
fn transform_faces_and_repeated_clauses_keep_independent_keyword_sources() {
    let card = cards().pop().unwrap();
    assert_eq!(card.declared_keywords(), [(0, "Flying"), (1, "Haste")]);
    let mut swapped = card.clone();
    swapped.card.faces.swap(0, 1);
    assert!(crate::draft_evidence(&[swapped.clone()]).is_err());
    assert!(
        compile_catalog(
            &default_ruleset().unwrap(),
            vec![swapped],
            None,
            CatalogRulesTextPolicy::RequireComplete
        )
        .is_err()
    );
    let result = catalog(vec![card], CatalogRulesTextPolicy::RequireComplete);
    assert!(
        result.catalog.faces[0]
            .keywords
            .contains(&result.catalog.registries.keywords.id_for("Flying").unwrap())
    );
    assert!(
        result.catalog.faces[1]
            .keywords
            .contains(&result.catalog.registries.keywords.id_for("Haste").unwrap())
    );
    assert_ne!(result.catalog.faces[0].id, result.catalog.faces[1].id);
    let mut source: serde_json::Value =
        serde_json::from_str(FIXTURE.lines().nth(1).unwrap()).unwrap();
    source["oracle_text"] = "Flying, flying\nFlying\nSoulshift 3".into();
    let repeated = compile(&source.to_string());
    assert_eq!(
        repeated.declared_keywords(),
        [
            (0, "Flying"),
            (0, "Flying"),
            (0, "Flying"),
            (0, "Soulshift")
        ]
    );
    catalog(
        vec![repeated],
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    );
}
#[test]
fn missing_unsupported_and_structured_keyword_text_does_not_gain_false_origins() {
    let line = FIXTURE.lines().next().unwrap();
    for text in ["Flying, nonsense", "Flying.", "Flying, soulshift nope"] {
        let mut source: serde_json::Value = serde_json::from_str(line).unwrap();
        source["oracle_text"] = text.into();
        assert!(compile_oracle_fixture(&source.to_string(), &default_ruleset().unwrap()).is_err());
    }
    let mut source: serde_json::Value = serde_json::from_str(line).unwrap();
    source["keywords"] = serde_json::json!([]);
    let inferred = compile(&source.to_string());
    assert_eq!(inferred.card.keywords, ["Flying", "Vigilance", "Haste"]);
    assert_eq!(
        inferred.declared_keywords(),
        [(0, "Flying"), (0, "Vigilance"), (0, "Haste")]
    );
    let mut source: crate::CardSource = serde_json::from_str(line).unwrap();
    source.oracle_text = None;
    let card = crate::compile_structured_card(source, &[], &default_ruleset().unwrap()).unwrap();
    assert!(card.frame_syntax.is_empty());
    assert_eq!(card.card.keywords.len(), 3);
    let result = catalog(vec![card], CatalogRulesTextPolicy::AllowSyntheticOverlay);
    assert!(result.frame_syntax.records.is_empty());
}
