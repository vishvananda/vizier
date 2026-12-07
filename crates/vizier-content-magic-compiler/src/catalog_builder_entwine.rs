//! Lower the modal additional cost through the ordinary cost vocabulary.
use crate::ability_spec::EntwineCostSpec;
use vizier_content_magic::{CatalogAssembler, CatalogError, CostExprId, EntwineDefinition};

pub(super) fn add(
    catalog: &mut CatalogAssembler,
    spec: Option<&EntwineCostSpec>,
) -> Result<Option<EntwineDefinition>, CatalogError> {
    spec.map(|spec| {
        let id: CostExprId = super::dense_id(catalog.cost_count())?;
        catalog.push_cost(spec.mana_cost.clone());
        Ok(EntwineDefinition {
            mana_cost: id,
            additional_costs: super::additional_cost::lower_costs(
                &spec.additional_costs,
                catalog.registries(),
            )?,
        })
    })
    .transpose()
}
