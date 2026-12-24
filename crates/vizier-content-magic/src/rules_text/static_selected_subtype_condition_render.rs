use crate::{
    DefinitionCatalog, StaticControllerScope, StaticObjectRelation, StaticOperation,
    StaticSelectorDefinition,
};

use super::super::token::{RulesTextToken, TermCase};
use super::TokenBuilder;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    let creature = catalog.registries.card_types.id_for("Creature")?;
    let [subtype] = selector.subtypes.as_slice() else {
        return None;
    };
    if selector.permanent_types != [creature]
        || !selector.excluded_permanent_types.is_empty()
        || selector.supertype.is_some()
        || selector.color.is_some()
        || selector.color_negated
        || selector.controller != StaticControllerScope::Any
        || selector.tapped.is_some()
        || selector.source_tapped.is_some()
        || selector.object_filter.is_some()
        || selector.attacking
        || selector.blocking
        || selector.object_relation != StaticObjectRelation::AttachedToSource
    {
        return None;
    }
    let keywords = operations
        .iter()
        .map(|operation| match operation {
            StaticOperation::GrantSelectedKeyword(keyword) => Some(*keyword),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    if keywords.is_empty() {
        return None;
    }
    let mut output = TokenBuilder::default();
    output.text("As long as enchanted creature is a ");
    output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    output.text(", it has ");
    super::append_keywords(&mut output, catalog, &keywords).ok()?;
    output.text(".");
    Some(output.finish())
}
