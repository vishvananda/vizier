use super::*;
use crate::{CatalogRulesTextPolicy, CompiledCard, compile_catalog, default_ruleset};
use vizier_core::Hash256;
fn card(kind: &str, text: &str) -> CompiledCard {
    crate::compile_oracle_fixture(
        &serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-0000000000e1",
            "name":"Evidence Probe", "layout":"normal", "type_line":kind,
            "oracle_text":text,
        })
        .to_string(),
        &default_ruleset().unwrap(),
    )
    .unwrap()
}
fn catalog(card: CompiledCard) -> crate::CompiledCatalog {
    compile_catalog(
        &default_ruleset().unwrap(),
        vec![card],
        Some(Hash256([9; 32])),
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap()
}
#[test]
fn admitted_receipts_preserve_frame_and_context_offsets_and_leaf_ownership() {
    const FIXTURES: &[&str] = &[
        include_str!("../../../fixtures/cards/registered-frame-costs.jsonl"),
        include_str!("../../../fixtures/cards/registered-keyword-procedures.jsonl"),
        include_str!("../../../fixtures/cards/registered-variable-constraints.jsonl"),
        include_str!("../../../fixtures/cards/registered-card-restrictions.jsonl"),
        include_str!("../../../fixtures/cards/registered-keyword-metadata.jsonl"),
        include_str!("../../../fixtures/cards/registered-parameterized-keywords.jsonl"),
    ];
    let ruleset = default_ruleset().unwrap();
    for line in FIXTURES
        .iter()
        .flat_map(|s| s.lines())
        .filter(|s| !s.is_empty())
    {
        let input = crate::compile_oracle_fixture(line, &ruleset).unwrap();
        let result = catalog(input);
        let syntax = &result.syntax_evidence;
        assert_eq!(
            syntax.uses().len(),
            result.frame_syntax.records.len() + result.ability_syntax.records.len()
        );
        for (key, receipt) in syntax.uses() {
            assert_eq!(receipt.carrier_hash, result.catalog.canonical_hash());
            assert_ne!(receipt.carrier_hash, result.canonical_hash);
            let span = receipt.span.as_ref().unwrap();
            assert_eq!((span.end - span.start) as usize, span.text.len());
            match key {
                UseKey::Ability {
                    ability,
                    syntax_form,
                    mechanic_id,
                    clause_index,
                    occurrence,
                    ..
                } => {
                    let binding = result
                        .ability_syntax
                        .records
                        .iter()
                        .filter(|b| b.subject.ability == *ability)
                        .nth(*occurrence as usize)
                        .unwrap();
                    assert_eq!(syntax_form, &binding.subject.syntax_form);
                    assert_eq!(mechanic_id, &binding.subject.mechanic_id);
                    let context = binding.subject.context.as_ref().unwrap();
                    assert_eq!(
                        *clause_index,
                        Some(u32::try_from(context.clause_index).unwrap())
                    );
                    assert_eq!(span.start as usize, context.source_start);
                    assert_eq!(span.text, context.clause);
                }
                UseKey::Frame {
                    card,
                    face,
                    clause_index,
                    occurrence,
                    ..
                } => {
                    let binding = result
                        .frame_syntax
                        .records
                        .iter()
                        .filter(|b| {
                            b.subject.card == *card
                                && b.subject.face == *face
                                && b.subject.source.clause_index == *clause_index as usize
                        })
                        .nth(*occurrence as usize)
                        .unwrap();
                    assert_eq!(span.start as usize, binding.subject.source.source_start);
                    assert_eq!(span.text, binding.subject.source.clause);
                }
            }
        }
    }
}
#[test]
fn syntax_projection_refuses_unknown_or_conflicting_registration_metadata() {
    let result = catalog(card("Creature", "Flying"));
    for mutation in 0..3 {
        let mut frames = result.frame_syntax.clone();
        let identity = &mut frames.records[0].syntax;
        match mutation {
            0 => identity.id = "unknown.registration",
            1 => identity.mechanic = "wrong.mechanic",
            2 => identity.fixtures = &["wrong/fixture.jsonl"],
            _ => unreachable!(),
        }
        assert!(project(&result.catalog, &frames, &result.ability_syntax).is_err());
    }
    let mut frames = result.frame_syntax.clone();
    frames.catalog_hash = Hash256::ZERO;
    assert!(project(&result.catalog, &frames, &result.ability_syntax).is_err());
    let mut abilities = result.ability_syntax.clone();
    abilities.catalog_hash = Hash256::ZERO;
    assert!(project(&result.catalog, &result.frame_syntax, &abilities).is_err());
    let mut receipts = result.syntax_evidence.uses().clone();
    receipts.values_mut().next().unwrap().location = "wrong.destination".into();
    let altered =
        SyntaxEvidence::new(result.syntax_evidence.forms().values().cloned(), receipts).unwrap();
    assert!(altered.verify(&result.syntax_evidence).is_err());
}
