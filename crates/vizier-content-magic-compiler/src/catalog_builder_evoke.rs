use super::{AdditionalCostDefinition, CatalogAssembler, CatalogError, CostExprId, costs};
use crate::source::NormalizedFace;

pub(super) fn add(
    catalog: &mut CatalogAssembler,
    face: &NormalizedFace,
) -> Result<(Option<CostExprId>, Vec<AdditionalCostDefinition>), CatalogError> {
    let mana = costs::add_typed_mana_cost(catalog, face.evoke_cost.as_ref())?;
    let additional = face
        .evoke_exile_color
        .map(|color| {
            vec![AdditionalCostDefinition::ExileCardFromHand {
                color: Some(color),
                mana_value_x: false,
                count: 1,
            }]
        })
        .unwrap_or_default();
    Ok((mana, additional))
}
