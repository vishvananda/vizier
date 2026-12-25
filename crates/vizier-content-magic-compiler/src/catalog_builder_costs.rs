use super::{
    CatalogAssembler, CatalogError, CostExprId, ManaCostExpr, ManaKind, ManaSymbol, parse_mana_kind,
};

pub(super) fn add_typed_mana_cost(
    catalog: &mut CatalogAssembler,
    cost: Option<&ManaCostExpr>,
) -> Result<Option<CostExprId>, CatalogError> {
    cost.map(|cost| {
        let id = catalog.next_cost_id()?;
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
    if let Some(paid) = symbol.strip_suffix("/P") {
        return match parse_mana_symbol(paid)? {
            ManaSymbol::Kind(kind) => Ok(ManaSymbol::Phyrexian(kind)),
            ManaSymbol::Hybrid(left, right) => Ok(ManaSymbol::PhyrexianHybrid(left, right)),
            ManaSymbol::Generic(_)
            | ManaSymbol::Variable
            | ManaSymbol::Snow
            | ManaSymbol::Phyrexian(_)
            | ManaSymbol::GenericHybrid(_, _)
            | ManaSymbol::PhyrexianHybrid(_, _) => Err(CatalogError::UnsupportedManaSymbol),
        };
    }
    if let Some((left, right)) = symbol.split_once('/') {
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
