use crate::{
    CardTypeChangeMode, DefinitionCatalog, PermanentType, StaticObjectRelation, StaticOperation,
    StaticSelectorDefinition,
};

use super::super::super::fragments::TokenBuilder;
use super::super::super::static_render::static_subject;
use super::super::super::token::RulesTextToken;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    if selector.object_relation != StaticObjectRelation::AttachedToSource
        || !replaces_with_enchantment(operations)
    {
        return None;
    }
    let (subject, singular) = static_subject(catalog, Some(selector), true).ok()?;
    if !singular {
        return None;
    }
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(" is an enchantment and loses all other card types.");
    Some(output.finish())
}

fn replaces_with_enchantment(operations: &[StaticOperation]) -> bool {
    matches!(
        operations,
        [StaticOperation::ChangeSelectedCardTypes {
            card_types: [Some(PermanentType::Enchantment), None, None, None],
            subtype: None,
            type_change: CardTypeChangeMode::Replace,
        }]
    )
}
