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
    }
    assert_eq!(
        checked, 12,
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
    assert_eq!(card.frame_syntax.len(), 4);
    for index in 0..4 {
        let mut missing = card.clone();
        missing.frame_syntax.remove(index);
        assert_eq!(
            missing
                .validate_frame_sources()
                .unwrap_err()
                .diagnostics
                .len(),
            1
        );
        refused(missing);
    }
    for mutation in 0..4 {
        let mut changed = card.clone();
        changed.frame_syntax[0] = changed.frame_syntax[0].clone().map(|mut source| {
            match mutation {
                0 => source.face_index = 1,
                1 => source.clause_index = 1,
                2 => source.source_start += 1,
                3 => source.clause.push(' '),
                _ => unreachable!(),
            }
            source
        });
        refused(changed);
    }
}

#[test]
fn input_provenance_preserves_origin_free_structured_frames() {
    let source: crate::CardSource = serde_json::from_str(KEYWORDS.lines().next().unwrap()).unwrap();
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
    let mut oracle = crate::CardCompilerInput::Oracle(source)
        .compile(&rules)
        .unwrap();
    let mut fabricated = structured;
    fabricated.frame_syntax = oracle.frame_syntax.clone();
    refused(fabricated);
    let semantic_hash = oracle.structured_evidence_hash();
    oracle.frame_syntax.clear();
    assert_eq!(oracle.structured_evidence_hash(), semantic_hash);
    refused(oracle);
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
