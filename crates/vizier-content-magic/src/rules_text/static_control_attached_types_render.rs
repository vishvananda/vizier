use crate::{
    DefinitionCatalog, StaticControllerScope, StaticObjectRelation, StaticSelectorDefinition,
};

use super::super::super::{
    fragments::TokenBuilder,
    token::{RulesTextToken, TermCase},
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
) -> Option<Vec<RulesTextToken>> {
    let selector = selector?;
    if selector.permanent_types.len() < 2
        || !selector.excluded_permanent_types.is_empty()
        || !selector.subtypes.is_empty()
        || selector.supertype.is_some()
        || selector.color.is_some()
        || selector.color_negated
        || selector.controller != StaticControllerScope::Any
        || selector.tapped.is_some()
        || selector.source_tapped.is_some()
        || selector.object_filter.is_some()
        || selector.predicate.is_some()
        || selector.attacking
        || selector.blocking
        || selector.object_relation != StaticObjectRelation::AttachedToSource
    {
        return None;
    }

    if selector.permanent_types.len() == crate::PermanentType::ALL.len()
        && crate::PermanentType::ALL.iter().all(|kind| {
            catalog
                .registries
                .card_types
                .id_for(kind.oracle_name())
                .is_some_and(|id| selector.permanent_types.contains(&id))
        })
    {
        return Some(vec![RulesTextToken::Text(
            "You control enchanted permanent.".to_owned(),
        )]);
    }
    let mut output = TokenBuilder::default();
    output.text("You control enchanted ");
    for (index, kind) in selector.permanent_types.iter().enumerate() {
        catalog.registries.card_types.get(*kind)?;
        if index > 0 {
            output.text(" ");
        }
        output.token(RulesTextToken::CardType(*kind, TermCase::Lowercase));
    }
    output.text(".");
    Some(output.finish())
}
