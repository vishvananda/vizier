use crate::{
    DefinitionCatalog, ManaColor, PermanentType, StaticObjectRelation, StaticOperation,
    StaticSelectorDefinition, card_name_by_semantic_hash, color_name,
};

use super::super::super::{
    fragments::TokenBuilder, static_render::static_subject, token::RulesTextToken,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    if let Some(rendered) = super::animation::render(catalog, selector, operations) {
        return Some(rendered);
    }
    if selector.object_relation == StaticObjectRelation::AttachedToSource {
        if let [
            StaticOperation::ChangeSelectedCardTypes {
                card_types,
                subtype: Some(subtype),
                ..
            },
            StaticOperation::SetConstantBasePowerToughness { power, toughness },
        ] = operations
            && card_types == &[Some(PermanentType::Creature), None, None, None]
        {
            let (subject, _) = static_subject(catalog, Some(selector), true).ok()?;
            let mut output = TokenBuilder::default();
            output.extend(subject);
            output.text(format!(
                " is a {subtype} with base power and toughness {power}/{toughness}."
            ));
            return Some(output.finish());
        }
        if let [
            StaticOperation::SetConstantBasePowerToughness { power, toughness },
            StaticOperation::GrantSelectedKeyword(keyword),
        ] = operations
        {
            let keyword = super::super::selected_keyword(catalog, *keyword).ok()?;
            let (subject, _) = static_subject(catalog, Some(selector), true).ok()?;
            let mut output = TokenBuilder::default();
            output.extend(subject);
            output.text(format!(
                " has base power and toughness {power}/{toughness} and has "
            ));
            output.token(keyword);
            output.text(".");
            return Some(output.finish());
        }
        if let [
            StaticOperation::ChangeSelectedCardTypes {
                card_types,
                subtype: Some(subtype),
                type_change: crate::CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
            },
            StaticOperation::SetConstantBasePowerToughness { power, toughness },
            StaticOperation::SetCardName(name_hash),
        ] = operations
            && card_types == &[Some(PermanentType::Creature), None, None, None]
        {
            let (name_id, _) = card_name_by_semantic_hash(catalog, *name_hash)?;
            let (subject, _) = static_subject(catalog, Some(selector), true).ok()?;
            let mut output = TokenBuilder::default();
            output.extend(subject);
            output.text(format!(
                " is a {subtype} with base power and toughness {power}/{toughness} named "
            ));
            output.token(RulesTextToken::LiteralCardName(name_id));
            output.text(". (It loses all other creature types and names.)");
            return Some(output.finish());
        }
    }
    let [
        StaticOperation::ChangeSelectedCardTypes {
            card_types,
            subtype: Some(subtype),
            type_change: crate::CardTypeChangeMode::Replace,
        },
        StaticOperation::SetColorSet(colors),
        StaticOperation::SetConstantBasePowerToughness { power, toughness },
        StaticOperation::SetCardName(name_hash),
    ] = operations
    else {
        return None;
    };
    if card_types != &[Some(PermanentType::Creature), None, None, None]
        || selector.object_relation != crate::StaticObjectRelation::AttachedToSource
    {
        return None;
    }
    let (name_id, _) = card_name_by_semantic_hash(catalog, *name_hash)?;
    let colors = color_words(*colors)?;
    let (subject, _) = static_subject(catalog, Some(selector), true).ok()?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(format!(
        " is a {colors} {subtype} creature with base power and toughness {power}/{toughness} named "
    ));
    output.token(RulesTextToken::LiteralCardName(name_id));
    output.text(".");
    Some(output.finish())
}

pub(crate) fn color_words(mask: u8) -> Option<String> {
    if mask & !0b1_1111 != 0 || mask == 0 {
        return None;
    }
    let mut colors = [
        (1, ManaColor::White),
        (2, ManaColor::Blue),
        (4, ManaColor::Black),
        (8, ManaColor::Red),
        (16, ManaColor::Green),
    ]
    .into_iter()
    .filter(|(bit, _)| mask & bit != 0)
    .map(|(_, color)| color_name(color))
    .collect::<Vec<_>>();
    if mask == 17 {
        colors.rotate_right(1);
    }
    match colors.as_slice() {
        [only] => Some((*only).to_owned()),
        [first, second] => Some(format!("{first} and {second}")),
        [.., last] => Some(format!(
            "{}, and {last}",
            colors[..colors.len() - 1].join(", ")
        )),
        [] => None,
    }
}
