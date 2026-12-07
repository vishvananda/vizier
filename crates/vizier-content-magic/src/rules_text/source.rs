use std::collections::BTreeMap;
use std::fmt;

use crate::{CardDefId, DefinitionCatalog};

/// Exact imported Oracle text, kept outside the match-critical cardpack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OracleTextSidecar {
    release: String,
    entries: BTreeMap<String, String>,
}

impl OracleTextSidecar {
    /// Builds a sidecar from `(oracle_id, oracle_text)` entries.
    ///
    /// # Errors
    ///
    /// Returns an error for an empty release, empty identity, or duplicate
    /// identity. Empty rules text is valid for cards with no abilities.
    pub fn new(
        release: impl Into<String>,
        entries: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self, OracleTextSidecarError> {
        let release = release.into();
        if release.trim().is_empty() {
            return Err(OracleTextSidecarError::EmptyRelease);
        }
        let mut indexed = BTreeMap::new();
        for (oracle_id, text) in entries {
            if oracle_id.trim().is_empty() {
                return Err(OracleTextSidecarError::EmptyOracleId);
            }
            if indexed.insert(oracle_id, text).is_some() {
                return Err(OracleTextSidecarError::DuplicateOracleId);
            }
        }
        Ok(Self {
            release,
            entries: indexed,
        })
    }

    #[must_use]
    pub fn release(&self) -> &str {
        &self.release
    }

    #[must_use]
    pub fn text(&self, oracle_id: &str) -> Option<&str> {
        self.entries.get(oracle_id).map(String::as_str)
    }

    #[must_use]
    pub fn text_for_card(&self, catalog: &DefinitionCatalog, card: CardDefId) -> Option<&str> {
        catalog
            .card(card)
            .and_then(|definition| self.text(&definition.oracle_id))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OracleTextSidecarError {
    EmptyRelease,
    EmptyOracleId,
    DuplicateOracleId,
}

impl fmt::Display for OracleTextSidecarError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyRelease => formatter.write_str("Oracle release is empty"),
            Self::EmptyOracleId => formatter.write_str("Oracle identity is empty"),
            Self::DuplicateOracleId => formatter.write_str("Oracle identity is duplicated"),
        }
    }
}

impl std::error::Error for OracleTextSidecarError {}
