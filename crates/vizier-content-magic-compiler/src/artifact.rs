use std::fmt;

use vizier_core::{CanonicalHasher, Hash256};
#[cfg(any(test, feature = "oracle-grammar"))]
use vizier_rules::Ruleset;
use vizier_rules::RulesetError;

use crate::{ArtifactError, CardCoverage, CatalogCompilationError, CatalogError, EvidenceError};
#[cfg(any(test, feature = "oracle-grammar"))]
use crate::{
    CardPackManifest, CatalogRulesTextPolicy, CompiledCard, EvidenceManifest, LoadedCardPack,
    compile_catalog, default_ruleset, encode_cardpack,
};

#[cfg(any(test, feature = "oracle-grammar"))]
const MAX_ARTIFACT_BYTES: usize = 16 * 1024 * 1024;

#[cfg(test)]
pub(crate) use compile_oracle_fixture_artifact as compile_cardpack_artifact;

#[cfg(test)]
pub(crate) fn compile_oracle_fixture_artifact(
    source: &str,
    evidence: &EvidenceManifest,
) -> Result<Vec<u8>, CardPackCompileError> {
    let fingerprint = oracle_fixture_fingerprint();
    compile_cardpack_artifact_with_rulesets(
        source,
        evidence,
        &default_ruleset()?,
        &crate::compiler_ruleset::stable_base_ruleset()?,
        fingerprint,
        crate::compile_oracle_fixture,
    )
}

#[cfg(test)]
pub(crate) fn compile_oracle_fixture_artifact_with_ruleset(
    source: &str,
    evidence: &EvidenceManifest,
    ruleset: &Ruleset,
) -> Result<Vec<u8>, CardPackCompileError> {
    compile_cardpack_artifact_with_rulesets(
        source,
        evidence,
        ruleset,
        ruleset,
        oracle_fixture_fingerprint(),
        crate::compile_oracle_fixture,
    )
}

#[cfg(test)]
pub(crate) fn encode_structured_fixture_artifact(
    cards: Vec<CompiledCard>,
    ruleset: &Ruleset,
) -> Result<Vec<u8>, CardPackCompileError> {
    let evidence = crate::draft_evidence(&cards)?;
    let promoted = crate::promote_cards(cards, &evidence)?;
    encode_promoted("", promoted, ruleset, oracle_fixture_fingerprint())
}

#[cfg(test)]
fn oracle_fixture_fingerprint() -> Hash256 {
    #[cfg(feature = "oracle-grammar")]
    {
        crate::OracleGrammarCompiler::compiler_hash()
    }
    #[cfg(not(feature = "oracle-grammar"))]
    {
        crate::compiler_hash()
    }
}

#[cfg(feature = "oracle-grammar")]
impl crate::OracleGrammarCompiler {
    /// Fingerprint of the pinned live Oracle Grammar frontend.
    #[must_use]
    pub fn compiler_hash() -> Hash256 {
        crate::compiler_fingerprint::oracle_grammar_hash(false)
    }

    /// Compile a cardpack from the pinned grammar and reviewed current evidence.
    ///
    /// # Errors
    /// Refuses unsupported inputs, stale evidence or an invalid artifact.
    pub fn compile_cardpack_artifact(
        &self,
        source: &str,
        evidence: &EvidenceManifest,
    ) -> Result<Vec<u8>, CardPackCompileError> {
        compile_oracle_grammar_artifact(source, evidence, false, |line, ruleset| {
            self.compile_json_line(line, ruleset)
        })
    }
}

#[cfg(feature = "oracle-grammar")]
impl crate::OracleGrammarSnapshot {
    /// Fingerprint of the exact pinned published archive frontend.
    #[must_use]
    pub fn compiler_hash() -> Hash256 {
        crate::compiler_fingerprint::oracle_grammar_hash(true)
    }

    /// Compile a cardpack against the verified published faces and current evidence.
    ///
    /// # Errors
    /// Refuses mismatched faces, unsupported inputs, stale evidence or an invalid artifact.
    pub fn compile_cardpack_artifact(
        &self,
        source: &str,
        evidence: &EvidenceManifest,
    ) -> Result<Vec<u8>, CardPackCompileError> {
        compile_oracle_grammar_artifact(source, evidence, true, |line, ruleset| {
            self.compile_json_line(line, ruleset)
        })
    }
}

#[cfg(feature = "oracle-grammar")]
fn compile_oracle_grammar_artifact(
    source: &str,
    evidence: &EvidenceManifest,
    published: bool,
    compile: impl Fn(&str, &Ruleset) -> Result<CompiledCard, Box<CardCoverage>>,
) -> Result<Vec<u8>, CardPackCompileError> {
    compile_cardpack_artifact_with_rulesets(
        source,
        evidence,
        &default_ruleset()?,
        &crate::compiler_ruleset::stable_base_ruleset()?,
        crate::compiler_fingerprint::oracle_grammar_hash(published),
        compile,
    )
}

#[cfg(any(test, feature = "oracle-grammar"))]
fn compile_cardpack_artifact_with_rulesets(
    source: &str,
    evidence: &EvidenceManifest,
    compile_ruleset: &Ruleset,
    base_ruleset: &Ruleset,
    compiler: Hash256,
    compile: impl Fn(&str, &Ruleset) -> Result<CompiledCard, Box<CardCoverage>>,
) -> Result<Vec<u8>, CardPackCompileError> {
    if source.len() > MAX_ARTIFACT_BYTES {
        return Err(CardPackCompileError::Artifact(
            ArtifactError::ArtifactTooLarge,
        ));
    }
    let cards = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| compile(line, compile_ruleset).map_err(CardPackCompileError::Compilation))
        .collect::<Result<Vec<_>, _>>()?;
    let stable = crate::compiler_ruleset::stable_base_ruleset()?;
    let evidence_base = if evidence.base_ruleset_hash == stable.hash() {
        &stable
    } else {
        base_ruleset
    };
    let promoted = crate::evidence::promote_with_base(cards, evidence, evidence_base)?;
    encode_promoted(source, promoted, base_ruleset, compiler)
}

#[cfg(any(test, feature = "oracle-grammar"))]
fn encode_promoted(
    source: &str,
    promoted: crate::PromotedCards,
    base_ruleset: &Ruleset,
    compiler_hash: Hash256,
) -> Result<Vec<u8>, CardPackCompileError> {
    // Admitted evidence commits the linked diagram or emblem programs.
    // Materialize those dependencies before the coverage inventory is encoded.
    let input_count = promoted.cards.len();
    let mut cards = crate::compiler_dungeon::with_dependencies(promoted.cards, base_ruleset, None)?;
    let mut coverage_cards = promoted.coverage.cards;
    for card in cards.iter_mut().skip(input_count) {
        card.coverage.status = if card.card.local_id.is_some() {
            crate::CoverageStatus::LocalValidated
        } else {
            crate::CoverageStatus::Verified
        };
        coverage_cards.push(card.coverage.clone());
    }
    let coverage = crate::CoverageReport::from_cards(coverage_cards);
    let compiled = compile_catalog(
        base_ruleset,
        cards,
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )?;
    let catalog = compiled.catalog;
    let ruleset = compiled.ruleset;
    let manifest = CardPackManifest {
        source_hash: card_source_hash(source.as_bytes()),
        compiler_hash,
        evidence_hash: promoted.evidence_hash,
        ruleset_hash: ruleset.hash(),
        catalog_hash: catalog.canonical_hash(),
        registry_hash: catalog.registry_hash(),
        required_capabilities: catalog.required_capabilities(),
    };
    encode_cardpack(&LoadedCardPack {
        catalog,
        ruleset,
        coverage,
        manifest,
        artifact_hash: Hash256::ZERO,
    })
    .map_err(CardPackCompileError::Artifact)
}

#[doc(hidden)]
#[must_use]
pub fn card_source_hash(bytes: &[u8]) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-card-source-v1");
    hash.bytes(bytes);
    hash.finish()
}

#[derive(Debug)]
pub enum CardPackCompileError {
    Compilation(Box<CardCoverage>),
    Evidence(EvidenceError),
    Catalog(CatalogError),
    Ruleset(RulesetError),
    Artifact(ArtifactError),
}

impl fmt::Display for CardPackCompileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "cardpack compilation error: {self:?}")
    }
}

impl std::error::Error for CardPackCompileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Evidence(error) => Some(error),
            Self::Catalog(error) => Some(error),
            Self::Ruleset(error) => Some(error),
            Self::Artifact(error) => Some(error),
            Self::Compilation(_) => None,
        }
    }
}

impl From<CatalogCompilationError> for CardPackCompileError {
    fn from(value: CatalogCompilationError) -> Self {
        match value {
            CatalogCompilationError::Admission(error) => Self::Artifact(error),
            CatalogCompilationError::Catalog(error) => Self::Catalog(error),
            CatalogCompilationError::Compilation(coverage) => Self::Compilation(coverage),
            CatalogCompilationError::RulesText(error) => {
                Self::Artifact(ArtifactError::RulesText(error))
            }
            CatalogCompilationError::Ruleset(error) => Self::Ruleset(error),
        }
    }
}

impl From<EvidenceError> for CardPackCompileError {
    fn from(value: EvidenceError) -> Self {
        Self::Evidence(value)
    }
}

impl From<CatalogError> for CardPackCompileError {
    fn from(value: CatalogError) -> Self {
        Self::Catalog(value)
    }
}

impl From<RulesetError> for CardPackCompileError {
    fn from(value: RulesetError) -> Self {
        Self::Ruleset(value)
    }
}

#[cfg(test)]
#[path = "artifact_catalog_tests.rs"]
mod catalog_tests;
