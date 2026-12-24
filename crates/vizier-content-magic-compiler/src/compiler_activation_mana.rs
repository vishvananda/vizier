use crate::ManaSymbol;

pub(super) fn parse_mana_symbol(value: &str) -> Option<ManaSymbol> {
    // Activation and casting costs share the catalog's typed symbol vocabulary.
    // Explicit {0} is handled by the activation envelope, not as a mana unit.
    let symbol = crate::catalog_builder::parse_mana_symbol(value).ok()?;
    (symbol != ManaSymbol::Generic(0)).then_some(symbol)
}
