use crate::{
    CatalogCompilationError, CatalogRulesTextPolicy, CompiledCard, FrameSyntaxSubject,
    compile_catalog, compile_oracle_fixture, default_ruleset,
};

const KEYWORDS: &str = include_str!("../../../fixtures/cards/registered-keyword-metadata.jsonl");
const PARAMETERIZED: &str =
    include_str!("../../../fixtures/cards/registered-parameterized-keywords.jsonl");

fn compile(source: &str) -> CompiledCard {
    compile_oracle_fixture(source, &default_ruleset().unwrap()).unwrap()
}

fn refused(card: CompiledCard) {
    for policy in [
        CatalogRulesTextPolicy::RequireComplete,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    ] {
        assert!(matches!(
            compile_catalog(&default_ruleset().unwrap(), vec![card.clone()], None, policy),
            Err(CatalogCompilationError::Compilation(coverage))
                if coverage.diagnostics.iter().any(|error| error.reason == crate::UnsupportedReason::InvalidSource)
        ));
    }
    assert!(crate::draft_evidence(&[card]).is_err());
}

#[test]
fn oracle_keyword_occurrences_remain_required_after_compilation() {
    let mut checked = 0;
    for source in KEYWORDS.lines().chain(PARAMETERIZED.lines()) {
        let card = compile(source);
        card.validate_frame_sources().unwrap();
        for (index, origin) in card.frame_syntax.iter().enumerate() {
            assert!(matches!(
                origin.value().subject,
                FrameSyntaxSubject::Keyword(_)
            ));
            let mut missing = card.clone();
            missing.frame_syntax.remove(index);
            let errors = missing.validate_frame_sources().unwrap_err();
            assert_eq!(errors.diagnostics.len(), 1, "{}", card.card.name);
            let error = &errors.diagnostics[0];
            assert_eq!(error.face, Some(origin.value().face_index));
            assert_eq!(error.reason, crate::UnsupportedReason::InvalidSource);
            refused(missing);
            checked += 1;
        }
        // Node lowering declares the plain keyword line through AST nodes.
        for (_, keyword) in card.declared_keywords() {
            let mut missing = card.clone();
            missing.card.keywords.retain(|listed| listed != keyword);
            let errors = missing.validate_frame_sources().unwrap_err();
            assert!(
                errors
                    .diagnostics
                    .iter()
                    .all(|error| error.reason == crate::UnsupportedReason::InvalidSource)
            );
            refused(missing);
            checked += 1;
        }
    }
    assert_eq!(
        checked, 31,
        "printed flags in plain, compound and transform fixtures"
    );
}

#[test]
fn repeated_keyword_claims_cannot_borrow_another_occurrence_or_face() {
    let mut source: serde_json::Value =
        serde_json::from_str(KEYWORDS.lines().last().unwrap()).unwrap();
    source["keywords"] = serde_json::json!(["Flying"]);
    source["card_faces"][0]["oracle_text"] = "Flying, flying\nFlying".into();
    source["card_faces"][1]["oracle_text"] = "Flying".into();
    let card = compile(&source.to_string());
    let declarations = card.declared_keywords();
    assert!(declarations.contains(&(0, "Flying")));
    assert!(declarations.contains(&(1, "Flying")));
    card.validate_frame_sources().unwrap();
    let mut swapped = card.clone();
    swapped.card.faces.swap(0, 1);
    refused(swapped);
    // Each printed occurrence and its face remain part of the sealed input.
    for (face, text) in [
        (0, "flying\nFlying"),
        (0, "Flying\nFlying"),
        (0, "Flying, flying"),
        (1, ""),
    ] {
        let mut changed = card.clone();
        changed.card.faces[face].oracle_text = text.to_owned();
        refused(changed);
    }
}

#[test]
fn input_provenance_preserves_origin_free_structured_frames() {
    let source: crate::CardSource = serde_json::from_str(KEYWORDS.lines().nth(1).unwrap()).unwrap();
    let rules = default_ruleset().unwrap();
    let mut structured_source = source.clone();
    structured_source.oracle_text = None;
    let structured = crate::compile_structured_card(structured_source, &[], &rules).unwrap();
    assert!(structured.frame_syntax.is_empty());
    structured.validate_frame_sources().unwrap();
    let compiled = compile_catalog(
        &rules,
        vec![structured.clone()],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    assert!(compiled.frame_syntax.records.is_empty());
    crate::draft_evidence(std::slice::from_ref(&structured)).unwrap();
    let oracle = compile(KEYWORDS.lines().nth(1).unwrap());
    assert!(!oracle.declared_keywords().is_empty());
    oracle.validate_frame_sources().unwrap();
    let form = vizier_content_text::syntax::SyntaxForm {
        id: "test.fabricated",
        mechanic: "test",
        recognizer: (),
        fixtures: &["fixture"],
    };
    let receipt = vizier_content_text::syntax::Recognized {
        form: &form,
        value: crate::FrameSource {
            face_index: 0,
            clause_index: 0,
            source_start: 0,
            clause: "Flying".to_owned(),
            subject: FrameSyntaxSubject::Keyword("Flying".to_owned()),
        },
    }
    .into_registered();
    let mut fabricated = structured;
    fabricated.frame_syntax.push(receipt);
    refused(fabricated);
    let mut changed = oracle.clone();
    changed.card.keywords.clear();
    refused(changed);
}

#[test]
fn owned_oracle_cost_and_restriction_receipts_cannot_be_erased() {
    for fixture in [
        include_str!("../../../fixtures/cards/registered-frame-costs.jsonl"),
        include_str!("../../../fixtures/cards/registered-keyword-procedures.jsonl"),
        include_str!("../../../fixtures/cards/registered-card-restrictions.jsonl"),
    ] {
        for source in fixture.lines() {
            let mut card = compile(source);
            if card.frame_syntax.is_empty() {
                continue;
            }
            card.frame_syntax.clear();
            refused(card);
        }
    }
}
