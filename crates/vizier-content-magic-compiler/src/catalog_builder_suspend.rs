//! Adds the typed suspend count and mana cost to a catalog face.

use super::{CatalogAssembler, CatalogError, CostExprId, dense_id};
use crate::source::SuspendSpec;

pub(super) fn add(
    catalog: &mut CatalogAssembler,
    spec: Option<&SuspendSpec>,
) -> Result<Option<vizier_content_magic::SuspendDefinition>, CatalogError> {
    spec.map(|spec| {
        let cost: CostExprId = dense_id(catalog.cost_count())?;
        catalog.push_cost(spec.mana_cost.clone());
        Ok(vizier_content_magic::SuspendDefinition {
            time_counters: spec.time_counters,
            cost,
        })
    })
    .transpose()
}
