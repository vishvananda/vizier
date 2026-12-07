//! Source-blind rendering of attached type lists and land animation across layers.
use super::fragments::TokenBuilder;
use super::token::{RulesTextToken, TermCase};
use crate::{
    AbilityDefinition, CardTypeChangeMode, DefinitionCatalog, PermanentType, StaticObjectRelation,
    StaticOperation, decode_static_operations,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<Vec<RulesTextToken>> {
    let first = ability.static_contributions.first()?;
    let selector = &first.selector;
    if selector.object_relation != StaticObjectRelation::AttachedToSource {
        return None;
    }
    let mut operations = Vec::new();
    for contribution in &ability.static_contributions {
        if contribution.condition.is_some() || &contribution.selector != selector {
            return None;
        }
        operations.extend(decode_static_operations(catalog.program(contribution.program)?).ok()?);
    }
    let mut output = TokenBuilder::default();
    output.extend(
        super::static_render::static_subject(catalog, Some(selector), true)
            .ok()?
            .0,
    );
    if let Some(tokens) = super::static_selected_render::characteristic_render::animation::render(
        catalog,
        selector,
        &operations,
    ) {
        return Some(tokens);
    }
    let [
        StaticOperation::ChangeSelectedCardTypes {
            card_types: [Some(PermanentType::Creature), None, None, None],
            subtype: Some(first),
            type_change: CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
        },
        rest @ ..,
    ] = operations.as_slice()
    else {
        return None;
    };
    if rest.is_empty() {
        return None;
    }
    output.text(" is a ");
    output.token(RulesTextToken::Subtype(
        catalog.registries.subtypes.id_for(first)?,
        TermCase::Canonical,
    ));
    for operation in rest {
        let StaticOperation::ChangeSelectedCardTypes {
            card_types: [None, None, None, None],
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::RetainExisting,
        } = operation
        else {
            return None;
        };
        output.text(" ");
        output.token(RulesTextToken::Subtype(
            catalog.registries.subtypes.id_for(subtype)?,
            TermCase::Canonical,
        ));
    }
    output.text(".");
    Some(output.finish())
}
