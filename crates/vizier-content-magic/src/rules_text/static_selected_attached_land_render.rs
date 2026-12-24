use crate::{
    CardTypeChangeMode, DefinitionCatalog, GrantedKeyword, ManaColor, PermanentType,
    StaticObjectRelation, StaticOperation, StaticSelectorDefinition,
};

use super::super::super::token::TermCase;
use super::super::super::{
    fragments::TokenBuilder, static_render::static_subject, token::RulesTextToken,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    let [
        StaticOperation::SetConstantBasePowerToughness { power, toughness },
        StaticOperation::SetColorSet(colors),
        StaticOperation::ChangeSelectedCardTypes {
            card_types,
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::RetainExisting,
        },
        StaticOperation::GrantSelectedKeyword(GrantedKeyword::Haste),
    ] = operations
    else {
        return None;
    };
    let land = catalog.registries.card_types.id_for("Land")?;
    let [selector_subtype] = selector.subtypes.as_slice() else {
        return None;
    };
    let subtype_name = catalog
        .registries
        .subtypes
        .get(*selector_subtype)?
        .external_id
        .as_str();
    if !matches!(
        subtype_name,
        "Plains" | "Island" | "Swamp" | "Mountain" | "Forest"
    ) {
        return None;
    }
    let creature = catalog
        .registries
        .card_types
        .id_for(PermanentType::Creature.oracle_name())?;
    if selector.object_relation != StaticObjectRelation::AttachedToSource
        || selector.permanent_types.as_slice() != [land]
        || !selector.excluded_permanent_types.is_empty()
        || selector.supertype.is_some()
        || selector.color.is_some()
        || selector.color_negated
        || selector.controller != crate::StaticControllerScope::Any
        || selector.tapped.is_some()
        || selector.source_tapped.is_some()
        || selector.object_filter.is_some()
        || selector.predicate.is_some()
        || selector.attacking
        || selector.blocking
        || card_types.as_slice() != [Some(PermanentType::Creature), None, None, None]
    {
        return None;
    }
    let color = ManaColor::from_runtime_bit(*colors)?;
    let subtype_id = catalog.registries.subtypes.id_for(subtype)?;
    let haste = super::super::selected_keyword(catalog, GrantedKeyword::Haste).ok()?;
    let (subject, _) = static_subject(catalog, Some(selector), true).ok()?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(format!(" is a {power}/{toughness} "));
    output.token(RulesTextToken::Color(color, TermCase::Lowercase));
    output.text(" ");
    output.token(RulesTextToken::Subtype(subtype_id, TermCase::Canonical));
    output.text(" ");
    output.token(RulesTextToken::CardType(creature, TermCase::Lowercase));
    output.text(" with ");
    output.token(haste);
    output.text(". It's still a ");
    output.token(RulesTextToken::CardType(land, TermCase::Lowercase));
    output.text(".");
    Some(output.finish())
}
