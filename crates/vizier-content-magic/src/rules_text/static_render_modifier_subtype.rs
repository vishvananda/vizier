use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextToken, TermCase};
use crate::{
    DefinitionCatalog, PermanentType, StaticControllerScope, StaticObjectRelation,
    StaticSelectorDefinition,
};

pub(super) fn other_subtype_subject(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    recognized_by_mechanic: bool,
) -> Option<Vec<RulesTextToken>> {
    let selector = selector?;
    if selector.object_relation != StaticObjectRelation::OtherThanSource
        || selector.subtypes.len() != 1
        || !selector.excluded_permanent_types.is_empty()
        || selector.supertype.is_some()
        || selector.color.is_some()
        || selector.color_negated
        || selector.tapped.is_some()
        || selector.source_tapped.is_some()
        || selector.object_filter.is_some()
        || selector.predicate.is_some()
        || selector.attacking
        || selector.blocking
    {
        return None;
    }
    let creature_type = catalog
        .registries
        .card_types
        .id_for(PermanentType::Creature.oracle_name());
    if creature_type.is_none_or(|creature| selector.permanent_types != [creature])
        || !matches!(
            selector.controller,
            StaticControllerScope::Any | StaticControllerScope::SourceController
        )
        || (!recognized_by_mechanic
            && selector.controller != StaticControllerScope::SourceController)
    {
        return None;
    }

    let mut subject = TokenBuilder::default();
    subject.text("Other ");
    subject.token(RulesTextToken::Subtype(
        selector.subtypes[0],
        TermCase::Canonical,
    ));
    subject.text(" creatures");
    if selector.controller == StaticControllerScope::SourceController {
        subject.text(" you control");
    }
    Some(subject.finish())
}
