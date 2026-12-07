use crate::{
    DefinitionCatalog, PermanentType, StaticObjectRelation, StaticOperation,
    StaticSelectorDefinition,
};

use super::super::token::RulesTextErrorKind;
use super::super::{fragments::TokenBuilder, static_render::static_subject, token::RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if selector.object_relation != StaticObjectRelation::AttachedToSource {
        return Ok(None);
    }
    if let [
        StaticOperation::ChangeSelectedCardTypes {
            card_types,
            subtype: Some(subtype),
            type_change: crate::CardTypeChangeMode::RetainExisting,
        },
        StaticOperation::SetColorSet(colors),
        StaticOperation::SetConstantBasePowerToughness { power, toughness },
    ] = operations
        && card_types
            == &[
                Some(PermanentType::Creature),
                Some(PermanentType::Land),
                None,
                None,
            ]
        && let Some(colors) = super::characteristic_render::aura::color_words(*colors)
    {
        let (subject, _) = static_subject(catalog, Some(selector), true)?;
        let mut output = TokenBuilder::default();
        output.extend(subject);
        output.text(format!(
            " is a {power}/{toughness} {colors} {subtype} creature that's still a land."
        ));
        return Ok(Some(output.finish()));
    }
    let names = operations
        .iter()
        .enumerate()
        .map(|(index, operation)| {
            let StaticOperation::ChangeSelectedCardTypes {
                card_types,
                subtype: Some(name),
                type_change,
            } = operation
            else {
                return None;
            };
            let expected = if index == 0 {
                crate::CardTypeChangeMode::ReplaceLandSubtypes
            } else {
                crate::CardTypeChangeMode::RetainExisting
            };
            (card_types == &[Some(PermanentType::Land), None, None, None]
                && *type_change == expected
                && crate::BasicLandType::ALL
                    .iter()
                    .any(|ty| ty.oracle_name() == *name))
            .then_some(*name)
        })
        .collect::<Option<Vec<_>>>();
    if let Some(names) = names
        && names.len() > 1
    {
        let (subject, _) = static_subject(catalog, Some(selector), true)?;
        let mut output = TokenBuilder::default();
        output.extend(subject);
        output.text(" is a ");
        for (index, name) in names.iter().enumerate() {
            if index > 0 {
                output.text(if index + 1 == names.len() {
                    if names.len() == 2 { " and " } else { ", and " }
                } else {
                    ", "
                });
            }
            output.text(*name);
        }
        output.text(".");
        return Ok(Some(output.finish()));
    }
    Ok(None)
}
