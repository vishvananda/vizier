use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{DefinitionCatalog, StaticObjectRelation, StaticSelectorDefinition};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if selector.is_none_or(|value| value.object_relation != StaticObjectRelation::AttachedToSource)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached land chosen color selector",
        ));
    }
    super::render_attached_rule(catalog, selector, " is the chosen color.")
}
