use crate::compiler_buyback::BuybackSpec;
use vizier_content_magic::{BuybackDefinition, CatalogAssembler, CatalogError, CostExprId};

pub(super) fn add(
    catalog: &mut CatalogAssembler,
    spec: Option<&BuybackSpec>,
) -> Result<Option<BuybackDefinition>, CatalogError> {
    spec.map(|spec| {
        let id: CostExprId = super::dense_id(catalog.cost_count())?;
        catalog.push_cost(spec.mana_cost.clone());
        Ok(BuybackDefinition {
            mana_cost: id,
            additional_costs: super::additional_cost::lower_costs(
                &spec.additional_costs,
                catalog.registries(),
            )?,
        })
    })
    .transpose()
}
