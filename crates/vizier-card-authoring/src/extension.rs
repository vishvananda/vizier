use crate::{AuthoredPack, AuthoringError, PreparedMtgCompiler};
use vizier_content_magic::{CoverageStatus, load_cardpack_with_reports};
use vizier_content_magic_compiler::{CardSource, extend_catalog};
use vizier_core::CanonicalHasher;
use vizier_magic::{CardPack, CardPackError};

impl PreparedMtgCompiler {
    /// Append local revisions to an admitted parent without relinking any IDs.
    /// The caller pins the parent artifact; native migration independently checks
    /// the complete prefix against the actual current game's content.
    ///
    /// # Errors
    /// Refuses invalid parents, duplicate revisions, unsupported rules and limits.
    pub fn extend_oracle(
        &self,
        parent_bytes: &[u8],
        mut sources: Vec<CardSource>,
    ) -> Result<AuthoredPack, AuthoringError> {
        if parent_bytes.len() > crate::MAX_SOURCE_BYTES * 2
            || sources.is_empty()
            || sources.len() > crate::MAX_LOCAL_CARDS
        {
            return Err(AuthoringError::Limit);
        }
        crate::check_source_size(&sources, crate::MAX_LOCAL_SOURCE_BYTES)?;
        for source in &sources {
            if source.local_id.is_none() || !source.oracle_id.is_empty() {
                return Err(AuthoringError::ExpectedLocalIdentity);
            }
        }
        sources.sort_by(|a, b| a.local_id.cmp(&b.local_id));
        let artifact = load_cardpack_with_reports(parent_bytes)
            .map_err(|error| AuthoringError::Admission(CardPackError::Artifact(error)))?;
        let parent_compiler_hash = artifact.pack().manifest.compiler_hash;
        let (parent, _, coverage) =
            CardPack::from_validated_artifact(artifact).map_err(AuthoringError::Admission)?;
        let parent_hash = parent.canonical_hash();
        let parent_catalog = parent.catalog();
        let parent_rules = parent.ruleset();
        if parent_hash != self.base_hash()
            && (parent_compiler_hash != crate::published::authoring_compiler_hash()
                || !parent_catalog.extends_without_relinking(self.base.pack.catalog()))
        {
            return Err(AuthoringError::BaseMismatch);
        }
        if parent_catalog
            .cards
            .iter()
            .filter(|c| c.local_id.is_some())
            .count()
            + sources.len()
            > crate::MAX_LOCAL_CARDS
        {
            return Err(AuthoringError::Limit);
        }
        let local = self.compile_local(&mut sources, parent_rules, true)?;
        let mut source_hash = CanonicalHasher::new(b"vizier-authored-extension-v1");
        source_hash.hash(self.base_hash());
        source_hash.hash(parent_hash);
        source_hash.bytes(&serde_json::to_vec(&sources).map_err(AuthoringError::Source)?);
        let mut coverage = coverage.cards;
        coverage.extend(local.iter().map(|card| {
            let mut item = card.coverage.clone();
            item.status = CoverageStatus::LocalValidated;
            item
        }));
        let compiled = extend_catalog(parent_catalog, parent_rules, local)
            .map_err(AuthoringError::Compilation)?;
        if !compiled.catalog.extends_without_relinking(parent_catalog) {
            return Err(AuthoringError::BaseMismatch);
        }
        drop(parent);
        self.finish_pack(source_hash.finish(), compiled, coverage)
    }
}
