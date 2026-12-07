use crate::{CardDefId, DefinitionCatalog};

use super::super::token::{
    RulesTextCoverageError, RulesTextError, RulesTextErrorKind, RulesTextRenderReport,
};
use super::{ReminderPolicy, RulesTextRenderer};

pub(super) fn card_error(card: CardDefId, kind: RulesTextErrorKind) -> RulesTextRenderReport {
    RulesTextRenderReport {
        blocks: Vec::new(),
        errors: vec![RulesTextError {
            card,
            ability: None,
            mechanic: None,
            kind,
        }],
    }
}

/// Requires canonical output for every public card definition in a catalog.
///
/// # Errors
///
/// Returns every missing or structurally invalid formatter contract.
pub fn validate_rules_text_coverage(
    catalog: &DefinitionCatalog,
) -> Result<(), RulesTextCoverageError> {
    let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
    let errors = catalog
        .cards
        .iter()
        .flat_map(|card| renderer.render_card(card.id).errors)
        .collect::<Vec<_>>();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(RulesTextCoverageError { errors })
    }
}
