//! Lower the printed converted-casting cost together with its source position.
use super::{CatalogAssembler, CatalogError, CompiledCard, CostExprId, costs};

pub(super) fn add(
    catalog: &mut CatalogAssembler,
    card: &CompiledCard,
    face_index: usize,
) -> Result<(Option<CostExprId>, Option<u32>), CatalogError> {
    let cost = costs::add_typed_mana_cost(
        catalog,
        card.card.faces[face_index].converted_cast_cost.as_ref(),
    )?;
    Ok((
        cost,
        crate::compiler_converted_cast::ordinal(card, face_index),
    ))
}
