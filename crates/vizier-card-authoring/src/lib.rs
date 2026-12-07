//! Cold, authoring-only compilation and native admission. No match mutation.
mod error;
mod extension;
mod presentation;
mod published;
mod session;
#[cfg(test)]
mod tests;
#[cfg(target_arch = "wasm32")]
#[allow(
    unsafe_code,
    reason = "the authoring WASM bridge requires fixed exported symbol names"
)]
mod wasm;
pub use error::AuthoringError;
pub use presentation::{AuthoredDefinition, AuthoredFace, CardReference, CatalogReference};
pub use session::AuthoringSession;

use vizier_content_magic::{
    CardCoverage, CardPackManifest, CoverageReport, CoverageStatus, LoadedCardPack, encode_cardpack,
};
use vizier_content_magic_compiler::{CardSource, CompiledCard, extend_catalog};
use vizier_core::{CanonicalHasher, Hash256};
use vizier_magic::CardPack;

pub const AUTHORING_ABI_VERSION: u32 = 1;

pub const MAX_SOURCE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_LOCAL_SOURCE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_LOCAL_CARDS: usize = 256;

pub struct PreparedMtgCompiler {
    bytes: Vec<u8>,
    hash: Hash256,
    catalog_hash: Hash256,
    base: published::PublishedBase,
    coverage: Vec<CardCoverage>,
    vocabulary: vizier_content_magic_compiler::AuthoringVocabulary,
    references: Vec<CatalogReference>,
}

pub struct AuthoredPack {
    pub bytes: Vec<u8>,
    pub base_hash: Hash256,
    pub catalog_hash: Hash256,
    pub pack_hash: Hash256,
    pub definitions: Vec<AuthoredDefinition>,
    pub references: Vec<CatalogReference>,
}

impl PreparedMtgCompiler {
    #[must_use]
    pub const fn base_hash(&self) -> Hash256 {
        self.hash
    }

    #[must_use]
    pub const fn vocabulary(&self) -> &vizier_content_magic_compiler::AuthoringVocabulary {
        &self.vocabulary
    }

    /// Compiles Oracle-only local drafts without accepting hidden keyword metadata.
    ///
    /// # Errors
    /// Refuses supplied keyword metadata and all ordinary compilation/admission failures.
    pub fn compile_oracle(&self, sources: Vec<CardSource>) -> Result<AuthoredPack, AuthoringError> {
        self.compose(sources, true)
    }

    /// Builds an immutable pack, enforcing canonical text, IR and native admission.
    ///
    /// # Errors
    /// Refuses official IDs in local additions, incomplete rules, duplicate local
    /// revisions, oversized input and any artifact/native verification failure.
    pub fn compile(&self, sources: Vec<CardSource>) -> Result<AuthoredPack, AuthoringError> {
        self.compose(sources, false)
    }

    fn compose(
        &self,
        mut sources: Vec<CardSource>,
        oracle_only: bool,
    ) -> Result<AuthoredPack, AuthoringError> {
        if sources.len() > MAX_LOCAL_CARDS {
            return Err(AuthoringError::Limit);
        }
        check_source_size(&sources, MAX_LOCAL_SOURCE_BYTES)?;
        if sources.is_empty() {
            return Ok(AuthoredPack {
                bytes: self.bytes.clone(),
                base_hash: self.hash,
                catalog_hash: self.catalog_hash,
                pack_hash: self.hash,
                definitions: Vec::new(),
                references: self.references.clone(),
            });
        }
        if sources
            .iter()
            .any(|source| source.local_id.is_none() || !source.oracle_id.is_empty())
        {
            return Err(AuthoringError::ExpectedLocalIdentity);
        }
        sources.sort_by(|left, right| left.local_id.cmp(&right.local_id));
        let rules = self.base.pack.ruleset();
        let local = self.compile_local(&mut sources, rules, oracle_only)?;
        let mut source_hash = CanonicalHasher::new(b"vizier-authored-pack-source-v1");
        source_hash.hash(self.hash);
        source_hash.bytes(&serde_json::to_vec(&sources).map_err(AuthoringError::Source)?);
        let mut coverage = self.coverage.clone();
        coverage.extend(local.iter().map(|card| {
            let mut coverage = card.coverage.clone();
            coverage.status = CoverageStatus::LocalValidated;
            coverage
        }));
        let compiled = extend_catalog(self.base.pack.catalog(), rules, local)
            .map_err(AuthoringError::Compilation)?;
        self.finish_pack(source_hash.finish(), compiled, coverage)
    }

    fn compile_local(
        &self,
        sources: &mut [CardSource],
        rules: &vizier_rules::Ruleset,
        oracle_only: bool,
    ) -> Result<Vec<CompiledCard>, AuthoringError> {
        if oracle_only && sources.iter().any(|source| !source.keywords.is_empty()) {
            return Err(AuthoringError::UnexpectedKeywordMetadata);
        }
        self.base.compile(sources, rules)
    }
}

fn check_source_size(sources: &[CardSource], limit: usize) -> Result<(), AuthoringError> {
    if serde_json::to_vec(sources)
        .map_err(AuthoringError::Source)?
        .len()
        > limit
    {
        return Err(AuthoringError::Limit);
    }
    Ok(())
}

impl PreparedMtgCompiler {
    fn finish_pack(
        &self,
        source_hash: Hash256,
        compiled: vizier_content_magic_compiler::CompiledCatalog,
        coverage: Vec<CardCoverage>,
    ) -> Result<AuthoredPack, AuthoringError> {
        let compiler_hash = published::authoring_compiler_hash();
        let catalog_hash = compiled.canonical_hash;
        let definitions = presentation::definitions(&compiled.catalog)?;
        let references = presentation::references(&compiled.catalog)?;
        let mut validation_hash = CanonicalHasher::new(b"vizier-local-native-admission-v1");
        validation_hash.hash(compiler_hash);
        validation_hash.hash(catalog_hash);
        let manifest = CardPackManifest {
            source_hash,
            compiler_hash,
            evidence_hash: validation_hash.finish(),
            ruleset_hash: compiled.ruleset.hash(),
            catalog_hash,
            registry_hash: compiled.catalog.registry_hash(),
            required_capabilities: compiled.catalog.required_capabilities(),
        };
        let bytes = encode_cardpack(&LoadedCardPack {
            catalog: compiled.catalog,
            ruleset: compiled.ruleset,
            coverage: CoverageReport::from_cards(coverage),
            manifest,
            artifact_hash: Hash256::ZERO,
        })
        .map_err(AuthoringError::Artifact)?;
        // No bytes or "validated" result escape until the actual runtime accepts
        // the encoded artifact, including its native handlers and invariants.
        let admitted = CardPack::from_artifact(&bytes).map_err(AuthoringError::Admission)?;
        Ok(AuthoredPack {
            bytes,
            base_hash: self.hash,
            catalog_hash,
            pack_hash: admitted.canonical_hash(),
            definitions,
            references,
        })
    }
}
