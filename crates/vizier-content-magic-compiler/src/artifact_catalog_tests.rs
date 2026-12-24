use super::*;
use crate::{CoverageStatus, PromotedCards, UnsupportedReason};

const SOURCE: &str = include_str!("../../../fixtures/cards/registered-frame-costs.jsonl");

fn promoted() -> (EvidenceManifest, PromotedCards) {
    let rules = default_ruleset().unwrap();
    let cards = SOURCE
        .lines()
        .map(|line| crate::compile_oracle_fixture(line, &rules).unwrap())
        .collect::<Vec<_>>();
    let evidence = crate::draft_evidence(&cards).unwrap();
    let promoted = crate::promote_cards(cards, &evidence).unwrap();
    assert!(
        promoted
            .cards
            .iter()
            .all(|card| card.coverage.status == CoverageStatus::Verified)
    );
    (evidence, promoted)
}

#[test]
fn aggregate_artifacts_recheck_promoted_source_obligations() {
    let (_, original) = promoted();
    let base = crate::compiler_ruleset::stable_base_ruleset().unwrap();
    for frame in [true, false] {
        let mut changed = original.clone();
        if frame {
            let card = changed
                .cards
                .iter_mut()
                .find(|card| !card.frame_syntax.is_empty())
                .unwrap();
            card.frame_syntax.clear();
        } else {
            let ability = changed
                .cards
                .iter_mut()
                .flat_map(|card| &mut card.abilities)
                .find(|ability| !ability.source.is_empty())
                .unwrap();
            ability.source.clear();
        }
        assert!(
            matches!(
                encode_promoted(SOURCE, changed, &base, oracle_fixture_fingerprint()),
                Err(CardPackCompileError::Compilation(coverage))
                    if coverage.diagnostics.iter().any(|diagnostic| diagnostic.reason == UnsupportedReason::InvalidSource)
            ),
            "lost {} origin",
            if frame { "frame" } else { "ability" }
        );
    }
}

#[test]
fn aggregate_admission_preserves_ruleset_pins_and_artifact_coverage() {
    let (evidence, promoted) = promoted();
    for base in [
        crate::compiler_ruleset::stable_base_ruleset().unwrap(),
        default_ruleset().unwrap(),
    ] {
        let expected_rules = crate::ruleset_for_cards(&base, &promoted.cards).unwrap();
        let expected_catalog =
            crate::build_catalog(promoted.cards.clone(), &expected_rules).unwrap();
        let bytes = compile_oracle_fixture_artifact_with_ruleset(SOURCE, &evidence, &base).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(loaded.ruleset.hash(), expected_rules.hash());
        assert_eq!(loaded.catalog, expected_catalog);
        assert_eq!(loaded.coverage, promoted.coverage);
        assert_eq!(loaded.manifest.evidence_hash, evidence.canonical_hash());
        assert_eq!(loaded.manifest.compiler_hash, oracle_fixture_fingerprint());
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
    }
    let mut missing = promoted;
    missing.coverage.cards.clear();
    assert!(matches!(
        encode_promoted(
            SOURCE,
            missing,
            &default_ruleset().unwrap(),
            oracle_fixture_fingerprint(),
        ),
        Err(CardPackCompileError::Artifact(_))
    ));
}

#[test]
fn a_release_comes_from_the_link_result() {
    use vizier_content_magic::content_parts::{produce_release, reassemble_release};
    let (evidence, _) = promoted();
    let linked = link_cardpack_with_rulesets(
        SOURCE,
        &evidence,
        &default_ruleset().unwrap(),
        &crate::compiler_ruleset::stable_base_ruleset().unwrap(),
        oracle_fixture_fingerprint(),
        crate::compile_oracle_fixture,
        None,
    )
    .unwrap();
    // The producer proves each row against the linked row before it returns.
    let release = produce_release(&linked).unwrap();
    assert_eq!(
        reassemble_release(&release).unwrap(),
        compile_oracle_fixture_artifact(SOURCE, &evidence).unwrap()
    );
}
