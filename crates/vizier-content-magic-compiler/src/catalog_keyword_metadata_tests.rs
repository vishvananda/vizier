//! Printed flags bind their card and face membership through actual recognition.
use super::*;
use crate::{CatalogRulesTextPolicy, compile_catalog, compile_oracle_fixture, default_ruleset};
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
    let expected = [
        vec!["Flying", "Vigilance", "Haste"],
        vec!["Flying"],
        vec!["Banding"],
        vec!["Devoid"],
        vec![],
        vec!["Haste"],
        vec!["Flying", "Haste"],
    ];
    for (card, names) in cards.iter().zip(expected) {
        assert_eq!(
            card.frame_syntax
                .iter()
                .map(|origin| match &origin.value().subject {
                    FrameSyntaxSubject::Keyword(name) => name.as_str(),
                    _ => panic!("unexpected frame"),
                })
                .collect::<Vec<_>>(),
            names
        );
        for origin in &card.frame_syntax {
            let source = origin.value();
            assert_eq!(source.clause_index, 0);
            assert_eq!(source.source_start, 0);
            assert_eq!(origin.identity().id, "mtg.frame.keyword-flags");
            assert_eq!(
                origin.identity().fixtures,
                ["fixtures/cards/registered-keyword-metadata.jsonl"]
            );
        }
        let mut plain = card.clone();
        if card.frame_syntax.is_empty() {
            // Exalted binds its triggered program through the AST.
            plain.abilities.clear();
        } else {
            plain.frame_syntax.clear();
            assert_eq!(
                plain.structured_evidence_hash(),
                card.structured_evidence_hash()
            );
        }
        assert!(crate::draft_evidence(&[plain.clone()]).is_err());
        crate::draft_evidence(std::slice::from_ref(card)).unwrap();
        assert!(
            compile_catalog(
                &default_ruleset().unwrap(),
                vec![plain],
                None,
                CatalogRulesTextPolicy::RequireComplete,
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
fn flag_binding_refuses_missing_card_or_face_membership_and_changed_names() {
    let input = cards();
    let result = catalog(input.clone(), CatalogRulesTextPolicy::RequireComplete);
    for location in [0, 1] {
        let mut changed = result.catalog.clone();
        if location == 0 {
            changed.cards[0].keywords.clear();
        } else {
            changed.faces[0].keywords.clear();
        }
        assert!(bind(prepare(&input).unwrap(), &changed).is_err());
    }
    let original = input[0].clone();
    let changed = compile(&FIXTURE.lines().next().unwrap().replace("Flying", "Shroud"));
    assert_eq!(original.abilities, changed.abilities);
    let changed = catalog(vec![changed], CatalogRulesTextPolicy::RequireComplete);
    assert!(bind(prepare(&[original]).unwrap(), &changed.catalog).is_err());
    let mut missing = input;
    missing[0].card.keywords.clear();
    assert!(prepare(&missing).is_err());
}
#[test]
fn transform_faces_and_repeated_clauses_keep_independent_keyword_sources() {
    let card = cards().pop().unwrap();
    let result = catalog(vec![card.clone()], CatalogRulesTextPolicy::RequireComplete);
    let records = &result.frame_syntax.records;
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].subject.source.face_index, 0);
    assert_eq!(records[1].subject.source.face_index, 1);
    assert_ne!(records[0].subject.face, records[1].subject.face);
    let mut wrong_face = result.catalog.clone();
    let back = wrong_face.faces[1].keywords.clone();
    wrong_face.faces[0].keywords = back;
    assert!(bind(prepare(&[card]).unwrap(), &wrong_face).is_err());
    let mut source: serde_json::Value =
        serde_json::from_str(FIXTURE.lines().next().unwrap()).unwrap();
    source["oracle_text"] = "Flying, flying\nFlying".into();
    source["keywords"] = serde_json::json!(["Flying"]);
    let repeated = compile(&source.to_string());
    assert_eq!(
        repeated
            .frame_syntax
            .iter()
            .map(|origin| (origin.value().clause_index, origin.value().source_start))
            .collect::<Vec<_>>(),
        [(0, 0), (0, 0), (1, "Flying, flying\n".len())]
    );
    assert_eq!(
        catalog(
            vec![repeated],
            CatalogRulesTextPolicy::AllowSyntheticOverlay
        )
        .frame_syntax
        .records
        .len(),
        3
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
    let explicit = compile(line);
    assert_eq!(inferred.card.keywords, explicit.card.keywords);
    assert_eq!(inferred.frame_syntax.len(), explicit.frame_syntax.len());
    for (inferred, explicit) in inferred.frame_syntax.iter().zip(&explicit.frame_syntax) {
        assert_eq!(
            inferred.value(),
            explicit.value(),
            "printed text is the same provenance witness"
        );
        assert_eq!(inferred.identity().id, explicit.identity().id);
    }
    let mut source: crate::CardSource = serde_json::from_str(line).unwrap();
    source.oracle_text = None;
    let card = crate::compile_structured_card(source, &[], &default_ruleset().unwrap()).unwrap();
    assert!(card.frame_syntax.is_empty());
    assert_eq!(card.card.keywords.len(), 3);
    let result = catalog(vec![card], CatalogRulesTextPolicy::AllowSyntheticOverlay);
    assert!(result.frame_syntax.records.is_empty());
}
