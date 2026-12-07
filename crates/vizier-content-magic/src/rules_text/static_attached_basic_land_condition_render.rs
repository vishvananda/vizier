use super::{
    AbilitySource, DefinitionCatalog, RulesTextToken, StaticControllerScope, StaticObjectRelation,
    StaticSelectorDefinition, TermCase, TokenBuilder, object_subject,
};

pub(super) fn attached_basic_land_condition_subject(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
) -> Option<Vec<RulesTextToken>> {
    let selector = selector?;
    let creature = catalog.registries.card_types.id_for("Creature")?;
    let [subtype] = selector.subtypes.as_slice() else {
        return None;
    };
    if selector.object_relation != StaticObjectRelation::Any
        || selector.controller != StaticControllerScope::Any
        || selector.permanent_types.as_slice() != [creature]
        || !selector.excluded_permanent_types.is_empty()
        || selector.color.is_some()
        || selector.tapped.is_some()
        || selector.source_tapped.is_some()
        || selector.attacking
        || selector.blocking
    {
        return None;
    }
    Some(vec![
        RulesTextToken::Subtype(*subtype, TermCase::Canonical),
        RulesTextToken::Text(" creatures".to_owned()),
    ])
}

pub(super) fn render_optional_source_untap(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("You may choose not to untap ");
    output.extend(object_subject(catalog, face, false));
    output.text(" during your untap step.");
    output.finish()
}
