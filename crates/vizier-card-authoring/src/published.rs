//! Prepare typed official content and compile local drafts with Oracle Grammar.
use std::cell::OnceCell;
use vizier_content_magic::load_cardpack_with_reports;
use vizier_content_magic_compiler::{
    CardSource, CatalogCompilationError, CompiledCard, OracleGrammarCompiler,
    OracleGrammarLoadError, OracleGrammarSnapshot, authoring_vocabulary_from_catalog,
    card_source_hash,
};
use vizier_core::{CanonicalHasher, Hash256};
use vizier_magic::CardPack;
use vizier_rules::Ruleset;

use crate::{AuthoringError, MAX_SOURCE_BYTES, PreparedMtgCompiler, presentation};

pub(super) struct PublishedBase {
    pub(super) pack: CardPack,
    grammar: OnceCell<Result<OracleGrammarCompiler, OracleGrammarLoadError>>,
}

impl PreparedMtgCompiler {
    /// Admit the official artifact and bind the exact published JSONL source bytes.
    ///
    /// # Errors
    /// Refuses mismatched sources, other compiler pins and invalid official packs.
    pub fn prepare_published(base_bytes: Vec<u8>, source: &[u8]) -> Result<Self, AuthoringError> {
        if base_bytes.len() > MAX_SOURCE_BYTES || source.len() > MAX_SOURCE_BYTES {
            return Err(AuthoringError::Limit);
        }
        let artifact = load_cardpack_with_reports(&base_bytes).map_err(AuthoringError::Artifact)?;
        let base = artifact.pack();
        if base.manifest.source_hash != card_source_hash(source)
            || base.manifest.compiler_hash != OracleGrammarSnapshot::compiler_hash()
            || base
                .catalog
                .cards
                .iter()
                .any(|card| card.local_id.is_some())
        {
            return Err(AuthoringError::BaseMismatch);
        }
        let vocabulary = authoring_vocabulary_from_catalog(&base.catalog)
            .ok_or(AuthoringError::PresentationReference)?;
        let references = presentation::references(&base.catalog)?;
        let (pack, manifest, coverage) =
            CardPack::from_validated_artifact(artifact).map_err(AuthoringError::Admission)?;
        Ok(Self {
            bytes: base_bytes,
            hash: pack.canonical_hash(),
            catalog_hash: manifest.catalog_hash,
            base: PublishedBase {
                pack,
                grammar: OnceCell::new(),
            },
            vocabulary,
            references,
            coverage: coverage.cards,
        })
    }
}

impl PublishedBase {
    pub(super) fn compile(
        &self,
        sources: &mut [CardSource],
        rules: &Ruleset,
    ) -> Result<Vec<CompiledCard>, AuthoringError> {
        let compiler = self
            .grammar
            .get_or_init(OracleGrammarCompiler::load)
            .as_ref()
            .map_err(|error| AuthoringError::OracleGrammar(error.to_string()))?;
        let compile = |source: &CardSource| {
            compiler
                .compile(source, rules)
                .map_err(CatalogCompilationError::Compilation)
                .map_err(AuthoringError::Compilation)
        };
        sources
            .iter_mut()
            .map(|source| {
                let mut draft = compile(source)?;
                if !source.keywords.is_empty() {
                    // Verify supplied hints, then use the printed reading for the
                    // canonical draft and its source identity.
                    source.keywords.clear();
                    draft = compile(source)?;
                }
                source.keywords.clone_from(&draft.card.keywords);
                Ok(draft)
            })
            .collect()
    }
}

pub(super) fn authoring_compiler_hash() -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-local-card-authoring-contract-v2");
    hash.hash(OracleGrammarCompiler::compiler_hash());
    hash.finish()
}
