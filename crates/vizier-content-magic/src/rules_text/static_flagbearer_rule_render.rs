use crate::DefinitionCatalog;

use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render(
    catalog: &DefinitionCatalog,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let subtype = catalog.registries.subtypes.id_for("Flagbearer").ok_or(
        RulesTextErrorKind::MissingSemanticToken(crate::SemanticTokenKind::Subtype),
    )?;
    Ok(vec![
        RulesTextToken::Text(
            "While an opponent is choosing targets as part of casting a spell they control or activating an ability they control, that player must choose at least one ".to_owned(),
        ),
        RulesTextToken::Subtype(subtype, TermCase::Canonical),
        RulesTextToken::Text(" on the battlefield if able.".to_owned()),
    ])
}
