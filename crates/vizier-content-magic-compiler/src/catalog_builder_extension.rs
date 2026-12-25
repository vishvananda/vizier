use super::{CatalogBuilder, collect_registries, validate_oracle_ids};
use crate::{CatalogAssembler, CatalogError, CompiledCard, DefinitionCatalog};
use vizier_rules::Ruleset;

/// The order appended cards take their IDs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppendOrder {
    /// By local ID: the Editor's authored additions, in authoring order.
    LocalId,
    /// By card identity, as a fresh build orders every card: a compliance
    /// case's overlay keeps the relative order a relink would give it, so an
    /// ability gained from another card keeps its place among its peers.
    Identity,
}

pub(crate) fn append(
    parent: &DefinitionCatalog,
    mut cards: Vec<CompiledCard>,
    named_sources: Vec<CompiledCard>,
    ruleset: &Ruleset,
    order: AppendOrder,
) -> Result<(DefinitionCatalog, Vec<crate::AbilityBinding>), CatalogError> {
    match order {
        AppendOrder::LocalId => cards.sort_by(|a, b| a.card.local_id.cmp(&b.card.local_id)),
        AppendOrder::Identity => cards.sort_by(|left, right| {
            crate::card_identity(&left.card.oracle_id, left.card.local_id.as_ref()).cmp(
                &crate::card_identity(&right.card.oracle_id, right.card.local_id.as_ref()),
            )
        }),
    }
    validate_oracle_ids(&cards)?;
    let additions = collect_registries(&cards, ruleset, Some(&parent.registries))?;
    let mut catalog = parent.clone();
    catalog.registries = additions;
    // Only a release with reserved IDs has gaps here.
    let assembler = if parent.has_dense_tables() {
        CatalogAssembler::from_catalog(catalog)
    } else {
        CatalogAssembler::from_release(catalog)
    };
    let mut builder = CatalogBuilder::with_catalog(assembler, true);
    builder.named_sources = named_sources;
    builder.build(cards)
}
