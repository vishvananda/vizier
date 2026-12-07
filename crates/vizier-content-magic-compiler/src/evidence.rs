//! Draft and verify retained Magic card evidence.
use crate::{CompiledCard, CoverageReport, CoverageStatus, evidence_v1};
pub use evidence_v1::{Error as EvidenceError, Manifest as EvidenceManifest};
use vizier_core::Hash256;
use vizier_rules::Ruleset;

pub const EVIDENCE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromotedCards {
    pub cards: Vec<CompiledCard>,
    pub coverage: CoverageReport,
    pub evidence_hash: Hash256,
}

/// Draft evidence against the frozen production base.
/// # Errors
/// Refuses unsupported/local cards and incomplete graph or syntax admission.
pub fn draft_evidence(cards: &[CompiledCard]) -> Result<EvidenceManifest, EvidenceError> {
    let base = crate::compiler_ruleset::stable_base_ruleset()
        .map_err(|error| EvidenceError::Draft(error.to_string()))?;
    evidence_v1::draft(cards, &base)
}

/// Promote after comparing the retained evidence against independent admission.
/// # Errors
/// Refuses changed profiles and missing, stale or extra retained data.
pub fn promote_cards(
    cards: Vec<CompiledCard>,
    manifest: &EvidenceManifest,
) -> Result<PromotedCards, EvidenceError> {
    let base = crate::compiler_ruleset::stable_base_ruleset()
        .map_err(|error| EvidenceError::Draft(error.to_string()))?;
    promote_with_base(cards, manifest, &base)
}
pub(crate) fn promote_with_base(
    mut cards: Vec<CompiledCard>,
    manifest: &EvidenceManifest,
    base: &Ruleset,
) -> Result<PromotedCards, EvidenceError> {
    let expected = evidence_v1::draft(&cards, base)?;
    manifest.verify(&expected)?;
    cards.sort_by(|a, b| a.card.oracle_id.cmp(&b.card.oracle_id));
    for card in &mut cards {
        card.coverage.status = CoverageStatus::Verified;
    }
    let coverage = CoverageReport::from_cards(cards.iter().map(|c| c.coverage.clone()));
    Ok(PromotedCards {
        cards,
        coverage,
        evidence_hash: manifest.canonical_hash(),
    })
}
