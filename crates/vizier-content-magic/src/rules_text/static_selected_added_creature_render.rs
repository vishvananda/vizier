use crate::{
    CardTypeChangeMode, DefinitionCatalog, PermanentType, StaticControllerScope,
    StaticObjectRelation, StaticOperation, StaticSelectorDefinition,
};

use super::super::super::{
    fragments::TokenBuilder, static_render::static_subject, token::RulesTextToken,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    let [subject_type] = selector.permanent_types.as_slice() else {
        return None;
    };
    let subject_type = catalog.registries.card_types.get(*subject_type)?;
    if subject_type.external_id == "Creature" {
        return None;
    }
    let [
        StaticOperation::ChangeSelectedCardTypes {
            card_types,
            subtype: None,
            type_change: CardTypeChangeMode::RetainExisting,
        },
        StaticOperation::SetConstantBasePowerToughness { power, toughness },
    ] = operations
    else {
        return None;
    };
    if !selector.excluded_permanent_types.is_empty()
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
        || card_types != &[Some(PermanentType::Creature), None, None, None]
    {
        return None;
    }

    let (subject, _) = static_subject(catalog, Some(selector), true).ok()?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(format!(
        " is a creature with base power and toughness {power}/{toughness} in addition to its other types."
    ));
    Some(output.finish())
}
