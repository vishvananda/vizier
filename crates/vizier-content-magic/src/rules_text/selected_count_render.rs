use super::{RulesTextErrorKind, RulesTextToken};
use crate::DefinitionCatalog;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    subtype: &str,
    power: i64,
    toughness: i64,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let subtype = catalog
        .registries
        .subtypes
        .id_for(subtype)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("counted subtype"))?;
    Ok(vec![
        RulesTextToken::Text(format!(
            "This creature gets {power:+}/{toughness:+} for each other "
        )),
        RulesTextToken::Subtype(subtype, super::TermCase::Canonical),
        RulesTextToken::Text(" you control.".into()),
    ])
}
