//! Magic ID/error adapters for the shared catalog definition index.
use crate::{CardDefId, CardDefinition, CatalogError};
use std::collections::BTreeMap;
use vizier_content_text::catalog::{DefinitionIndexBuilder, DefinitionIndexError};

/// Retain the checked identity index so an append visits only new definitions.
#[derive(Debug, Clone)]
pub(crate) struct CardIndex {
    identities: DefinitionIndexBuilder<CardDefId>,
    by_oracle: BTreeMap<String, CardDefId>,
}

impl Default for CardIndex {
    fn default() -> Self {
        Self {
            identities: DefinitionIndexBuilder::new(usize::MAX, |id: CardDefId| {
                usize::try_from(id.index()).ok()
            }),
            by_oracle: BTreeMap::new(),
        }
    }
}
impl CardIndex {
    pub(crate) fn sparse() -> Self {
        Self {
            identities: DefinitionIndexBuilder::new_sparse(usize::MAX, |id: CardDefId| {
                usize::try_from(id.index()).ok()
            }),
            by_oracle: BTreeMap::new(),
        }
    }
    pub(crate) fn append<'a>(
        &mut self,
        cards: impl IntoIterator<Item = &'a CardDefinition>,
    ) -> Result<(), CatalogError> {
        for card in cards {
            let identity = crate::card_identity(&card.oracle_id, card.local_id.as_ref())
                .ok_or(CatalogError::InvalidReference)?;
            let key = match identity {
                crate::CardIdentity::Oracle(id) => format!("oracle:{id}"),
                crate::CardIdentity::Local(id) => {
                    format!("local:{}:{}:{}", id.namespace, id.card, id.revision)
                }
            };
            self.identities
                .insert(&key, card.id)
                .map_err(|error| match error {
                    DefinitionIndexError::Capacity => CatalogError::Capacity,
                    DefinitionIndexError::NonCanonicalId => CatalogError::InvalidReference,
                    DefinitionIndexError::DuplicateKey => CatalogError::DuplicateOracleId,
                })?;
            if card.local_id.is_none() {
                self.by_oracle.insert(card.oracle_id.clone(), card.id);
            }
        }
        Ok(())
    }

    pub(crate) fn id_for_oracle(&self, oracle: &str) -> Option<CardDefId> {
        self.by_oracle.get(oracle).copied()
    }

    pub(crate) fn same_lookup(&self, other: &Self) -> bool {
        self.by_oracle == other.by_oracle
    }
}
