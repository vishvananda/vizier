use super::{
    CatalogAssembler, CatalogError, CostExprId, ManaCostExpr, ManaKind, ManaSymbol, dense_id,
    parse_mana_kind,
};

pub(super) fn add_typed_mana_cost(
    catalog: &mut CatalogAssembler,
    cost: Option<&ManaCostExpr>,
) -> Result<Option<CostExprId>, CatalogError> {
    cost.map(|cost| {
        let id = dense_id(catalog.cost_count())?;
        catalog.push_cost(cost.clone());
        Ok(id)
    })
    .transpose()
}

pub(crate) fn parse_mana_cost(symbols: &[String]) -> Result<ManaCostExpr, CatalogError> {
    symbols
        .iter()
        .map(|symbol| parse_mana_symbol(symbol))
        .collect::<Result<Vec<_>, _>>()
        .map(|symbols| ManaCostExpr { symbols })
}

pub(super) fn add_escape(
    catalog: &mut CatalogAssembler,
    spec: Option<&crate::compiler_escape::EscapeSpec>,
) -> Result<Option<vizier_content_magic::EscapeDefinition>, CatalogError> {
    spec.map(|spec| {
        let cost = add_typed_mana_cost(catalog, Some(&spec.mana_cost))?
            .ok_or(CatalogError::InvalidReference)?;
        Ok(vizier_content_magic::EscapeDefinition {
            cost,
            exile_count: spec.exile_count,
        })
    })
    .transpose()
}

pub(crate) fn parse_mana_symbol(symbol: &str) -> Result<ManaSymbol, CatalogError> {
    if let Ok(value) = symbol.parse() {
        return Ok(ManaSymbol::Generic(value));
    }
    if symbol == "X" {
        return Ok(ManaSymbol::Variable);
    }
    if symbol == "S" {
        return Ok(ManaSymbol::Snow);
    }
    if let Some((left, right)) = symbol.split_once('/') {
        if right == "P" {
            return Ok(ManaSymbol::Phyrexian(parse_mana_kind(left)?));
        }
        let right_kind = parse_mana_kind(right)?;
        if let Ok(generic) = left.parse() {
            if generic != 2 || right_kind == ManaKind::Colorless {
                return Err(CatalogError::UnsupportedManaSymbol);
            }
            return Ok(ManaSymbol::GenericHybrid(generic, right_kind));
        }
        let left_kind = parse_mana_kind(left)?;
        if left_kind == right_kind
            || left_kind == ManaKind::Colorless
            || right_kind == ManaKind::Colorless
        {
            return Err(CatalogError::UnsupportedManaSymbol);
        }
        return Ok(ManaSymbol::Hybrid(left_kind, right_kind));
    }
    Ok(ManaSymbol::Kind(parse_mana_kind(symbol)?))
}
