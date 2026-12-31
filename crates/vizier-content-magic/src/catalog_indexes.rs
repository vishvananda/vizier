//! Finalized lookup indexes bound to exact immutable definition storage.
//!
//! The binding is construction evidence, not an admission result: all other
//! graph/rules checks still run. Public row mutations detach the table storage,
//! so stale indexes can only use the full reconstruction/equality path.
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    AbilityDefId, AbilityDefinition, AbilityLinkRole, AbilityOwner, CardDefId, CardDefinition,
    CardNameId, CatalogError, CatalogTable,
};

#[derive(Debug, Clone, Default)]
pub(crate) struct CatalogIndexes {
    cards: crate::catalog_table::TableIdentity<CardDefinition>,
    abilities: crate::catalog_table::TableIdentity<AbilityDefinition>,
    identities: crate::definition_index::CardIndex,
    names: BTreeMap<CardNameId, CardDefId>,
    owner_ordinals: BTreeMap<(AbilityOwner, u32), AbilityDefId>,
    pairs: BTreeMap<(AbilityOwner, u32), AbilityDefId>,
    link_groups: BTreeMap<(AbilityOwner, u32), Vec<AbilityDefId>>,
    pub(crate) exalted_counter: Option<AbilityDefId>,
    conjurable_definitions: BTreeSet<CardDefId>,
}

// Storage/provenance does not participate in semantic catalog equality.
impl PartialEq for CatalogIndexes {
    fn eq(&self, other: &Self) -> bool {
        self.identities.same_lookup(&other.identities)
            && self.names == other.names
            && self.owner_ordinals == other.owner_ordinals
            && self.exalted_counter == other.exalted_counter
            && self.pairs == other.pairs
            && self.link_groups == other.link_groups
            && self.conjurable_definitions == other.conjurable_definitions
    }
}
impl Eq for CatalogIndexes {}

impl CatalogIndexes {
    pub(crate) fn matches(
        &self,
        cards: &CatalogTable<CardDefinition>,
        abilities: &CatalogTable<AbilityDefinition>,
    ) -> bool {
        self.cards.matches(cards) && self.abilities.matches(abilities)
    }

    pub(crate) fn from_cards(cards: &CatalogTable<CardDefinition>) -> Result<Self, CatalogError> {
        Self::default().extend_cards(cards, 0)
    }
    pub(crate) fn from_sparse_cards(
        cards: &CatalogTable<CardDefinition>,
    ) -> Result<Self, CatalogError> {
        Self {
            identities: crate::definition_index::CardIndex::sparse(),
            ..Self::default()
        }
        .extend_cards(cards, 0)
    }

    /// Only the append-only assembler can retain prefix evidence across writes.
    pub(crate) fn extend_cards(
        &self,
        cards: &CatalogTable<CardDefinition>,
        start: usize,
    ) -> Result<Self, CatalogError> {
        let mut result = self.clone();
        result.identities.append(cards.iter().skip(start))?;
        for card in cards.iter().skip(start) {
            result.names.entry(card.name).or_insert(card.id);
        }
        result.cards = cards.identity();
        Ok(result)
    }

    pub(crate) fn finish_abilities(
        &mut self,
        abilities: &CatalogTable<AbilityDefinition>,
        start: usize,
    ) -> Result<(), CatalogError> {
        for ability in abilities.iter().skip(start) {
            if crate::exalted::is_counter_ordinal(ability.ordinal) {
                self.exalted_counter.get_or_insert(ability.id);
            }
            self.conjurable_definitions
                .extend(ability.named_conjure_definitions.iter().copied());
            self.owner_ordinals
                .entry((ability.owner, ability.ordinal))
                .or_insert(ability.id);
            if let Some(link) = ability.link {
                self.link_groups
                    .entry((ability.owner, link.group))
                    .or_default()
                    .push(ability.id);
            }
            if let Some(link) = ability
                .link
                .filter(|link| link.role == AbilityLinkRole::Pair)
                && self
                    .pairs
                    .insert((ability.owner, link.group), ability.id)
                    .is_some()
            {
                return Err(CatalogError::InvalidReference);
            }
        }
        self.abilities = abilities.identity();
        Ok(())
    }

    pub(crate) fn validate(
        &self,
        cards: &CatalogTable<CardDefinition>,
        abilities: &CatalogTable<AbilityDefinition>,
    ) -> Result<(), CatalogError> {
        if self.matches(cards, abilities) {
            return Ok(());
        }
        let mut rebuilt = if cards.is_dense() {
            Self::from_cards(cards)?
        } else {
            Self::from_sparse_cards(cards)?
        };
        rebuilt.finish_abilities(abilities, 0)?;
        if *self != rebuilt {
            return Err(CatalogError::InvalidReference);
        }
        Ok(())
    }

    pub(crate) fn can_conjure_named(&self, definition: CardDefId) -> bool {
        self.conjurable_definitions.contains(&definition)
    }

    pub(crate) fn id_for_oracle(&self, oracle: &str) -> Option<CardDefId> {
        self.identities.id_for_oracle(oracle)
    }
    pub(crate) fn definition_for_name(&self, name: CardNameId) -> Option<CardDefId> {
        self.names.get(&name).copied()
    }
    pub(crate) fn ability_on_owner(
        &self,
        owner: AbilityOwner,
        ordinal: u32,
    ) -> Option<AbilityDefId> {
        self.owner_ordinals.get(&(owner, ordinal)).copied()
    }
    pub(crate) fn linked_pair(&self, owner: AbilityOwner, group: u32) -> Option<AbilityDefId> {
        self.pairs.get(&(owner, group)).copied()
    }
    /// The abilities of one link group of an owner, in catalog order.
    pub(crate) fn link_group(&self, owner: AbilityOwner, group: u32) -> &[AbilityDefId] {
        self.link_groups
            .get(&(owner, group))
            .map_or(&[], Vec::as_slice)
    }
}
