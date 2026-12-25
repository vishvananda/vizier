//! Stable per-card syntax evidence from independently admitted, card-local graphs.
//!
//! This cold draft supplies retained evidence v1; promotion compares it independently.
//! IDs in its receipts are local to one card's complete catalog, including tokens
//! and generated companions. Unrelated cards cannot renumber them or its carrier.
use crate::{
    CardIdentity, CatalogCompilationError, CatalogRulesTextPolicy, CompiledCard, LocalCardId,
    compile_catalog,
};
use std::collections::BTreeMap;
use vizier_content_text::syntax_evidence::SyntaxEvidence;
use vizier_core::Hash256;
use vizier_rules::Ruleset;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum CardKey {
    Oracle(String),
    Local(LocalCardId),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardEvidence {
    /// The complete isolated catalog, even when the card has no printed origins.
    pub catalog_hash: Hash256,
    /// Rules graph comparison across printings; the full catalog remains the carrier.
    pub semantic_catalog_hash: Hash256,
    pub ruleset_hash: Hash256,
    pub syntax: SyntaxEvidence<crate::syntax_evidence::UseKey>,
}

/// Admit each complete card graph and retain its shared syntax receipts.
///
/// Uses the same source, program, catalog and complete-rendering boundaries as
/// aggregate compilation. Callers must keep the base ruleset pinned; this does
/// not certify an aggregate's cross-card composition or promote local cards.
/// # Errors
/// Refuses invalid/duplicate identities, unsupported cards and any independent
/// graph admission, syntax binding or complete rules-text failure.
pub fn draft(
    cards: &[CompiledCard],
    base_ruleset: &Ruleset,
) -> Result<BTreeMap<CardKey, CardEvidence>, Error> {
    crate::catalog_builder::validate_oracle_ids(cards).map_err(CatalogCompilationError::Catalog)?;
    let mut evidence = BTreeMap::new();
    let names = compiled_dependency_names(cards);
    for card in cards {
        if card.coverage.status == crate::CoverageStatus::Unsupported {
            return Err(Error::Compilation(CatalogCompilationError::Compilation(
                Box::new(card.coverage.clone()),
            )));
        }
        let identity = crate::card_identity(&card.card.oracle_id, card.card.local_id.as_ref())
            .ok_or(CatalogCompilationError::Catalog(
                crate::CatalogError::InvalidReference,
            ))?;
        let key = match identity {
            CardIdentity::Oracle(id) => CardKey::Oracle(id.into()),
            CardIdentity::Local(id) => CardKey::Local(id.clone()),
        };
        let graph = CompiledCard::with_named_conjure_dependencies(
            crate::compiler_meld::sources::evidence_graph(card, cards),
            |name| {
                names.get(name).copied().flatten().cloned().ok_or_else(|| {
                    let missing = if card.specialize_version_names().any(|part| part == name) {
                        crate::CatalogError::IncompleteSpecializeFamily
                    } else {
                        crate::CatalogError::InvalidReference
                    };
                    Error::CardCompilation {
                        card: key.clone(),
                        error: CatalogCompilationError::Catalog(missing),
                    }
                })
            },
        )?;
        let compiled = compile_catalog(
            base_ruleset,
            graph,
            None,
            CatalogRulesTextPolicy::RequireComplete,
        )
        .map_err(|error| match error {
            CatalogCompilationError::Admission(error) => Error::Admission {
                card: key.clone(),
                error,
            },
            error => Error::CardCompilation {
                card: key.clone(),
                error,
            },
        })?;
        let value = CardEvidence {
            // Admission bound both sets of receipts to this exact catalog.
            catalog_hash: compiled.frame_syntax.catalog_hash,
            semantic_catalog_hash: semantic_catalog_hash(compiled.catalog),
            ruleset_hash: compiled.ruleset.hash(),
            syntax: compiled.syntax_evidence,
        };
        vizier_content_text::evidence::insert_record(&mut evidence, key, value)
            .map_err(|_| CatalogCompilationError::Catalog(crate::CatalogError::InvalidReference))?;
    }
    Ok(evidence)
}

fn compiled_dependency_names(cards: &[CompiledCard]) -> BTreeMap<&str, Option<&CompiledCard>> {
    let mut names = BTreeMap::new();
    if cards
        .iter()
        .any(|card| card.named_conjure_dependencies().next().is_some())
    {
        for card in cards.iter().filter(|card| {
            card.card.layout == crate::Layout::Normal && card.card.local_id.is_none()
        }) {
            names
                .entry(card.card.name.as_str())
                .and_modify(|existing| *existing = None)
                .or_insert(Some(card));
        }
    }
    names
}

fn semantic_catalog_hash(mut rules: crate::DefinitionCatalog) -> Hash256 {
    for printing in &mut rules.printings {
        *printing = crate::PrintingDefinition {
            id: printing.id,
            card: printing.card,
            source_schema_version: printing.source_schema_version,
            printing_id: None,
            set_code: None,
            collector_number: None,
            games: Vec::new(),
            source_uri: None,
        };
    }
    // Original expansion identity, frames, restrictions, costs, declarations,
    // generated companions and programs remain in this complete graph projection.
    let mut hash = vizier_core::CanonicalHasher::new(b"vizier-magic-card-semantics-v1");
    hash.hash(rules.canonical_hash());
    hash.finish()
}

#[derive(Debug)]
pub enum Error {
    Compilation(CatalogCompilationError),
    CardCompilation {
        card: CardKey,
        error: CatalogCompilationError,
    },
    Admission {
        card: CardKey,
        error: crate::ArtifactError,
    },
}
impl From<CatalogCompilationError> for Error {
    fn from(error: CatalogCompilationError) -> Self {
        Self::Compilation(error)
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "per-card syntax evidence: {self:?}")
    }
}
impl std::error::Error for Error {}

#[cfg(test)]
#[path = "card_syntax_evidence_tests.rs"]
mod tests;
