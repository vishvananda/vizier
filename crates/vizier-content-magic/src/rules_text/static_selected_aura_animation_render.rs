use crate::{
    CardTypeChangeMode, DefinitionCatalog, GrantedKeyword, PermanentType, StaticObjectRelation,
    StaticOperation, StaticSelectorDefinition,
};

use super::super::super::{static_render::static_subject, token::RulesTextToken};

pub(in crate::rules_text) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    if selector.object_relation != StaticObjectRelation::AttachedToSource {
        return None;
    }
    if catalog
        .registries
        .card_types
        .id_for("Artifact")
        .is_some_and(|artifact| selector.permanent_types == [artifact])
        && let [
            StaticOperation::ChangeSelectedCardTypes {
                card_types,
                subtype: None,
                type_change: CardTypeChangeMode::RetainExisting,
            },
            StaticOperation::SetConstantBasePowerToughness { power, toughness },
        ] = operations
        && card_types == &[Some(PermanentType::Creature), None, None, None]
    {
        return append_subject(
            catalog,
            selector,
            format!(
                " is a creature with base power and toughness {power}/{toughness} in addition to its other types."
            ),
        );
    }

    let land = catalog.registries.card_types.id_for("Land")?;
    if selector.permanent_types != [land] {
        return None;
    }
    let [
        StaticOperation::ChangeSelectedCardTypes {
            card_types,
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::RetainExisting,
        },
        remaining @ ..,
    ] = operations
    else {
        return None;
    };
    if card_types != &[Some(PermanentType::Creature), None, None, None] {
        return None;
    }
    let (colors, remaining) = match remaining.first() {
        Some(StaticOperation::SetColorSet(colors)) => (Some(*colors), &remaining[1..]),
        _ => (None, remaining),
    };
    let [
        StaticOperation::SetConstantBasePowerToughness { power, toughness },
        keyword_operations @ ..,
    ] = remaining
    else {
        return None;
    };
    let keywords = keyword_operations
        .iter()
        .map(|operation| match operation {
            StaticOperation::GrantSelectedKeyword(keyword) => Some(*keyword),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let phrase = land_characteristics_phrase(subtype, colors, *power, *toughness, &keywords)?;
    append_subject(catalog, selector, phrase)
}

fn append_subject(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    phrase: String,
) -> Option<Vec<RulesTextToken>> {
    let (mut subject, singular) = static_subject(catalog, Some(selector), true).ok()?;
    singular.then_some(())?;
    subject.push(RulesTextToken::Text(phrase));
    Some(subject)
}

fn land_characteristics_phrase(
    subtype: &str,
    colors: Option<u8>,
    power: i64,
    toughness: i64,
    keywords: &[GrantedKeyword],
) -> Option<String> {
    let color_words = match colors {
        Some(colors) => format!("{} ", super::aura::color_words(colors)?),
        None => String::new(),
    };
    let mut phrase = format!(" is a {power}/{toughness} {color_words}{subtype} creature");
    if !keywords.is_empty() {
        let keyword_names = keywords
            .iter()
            .map(|keyword| keyword.oracle_name().to_ascii_lowercase())
            .collect::<Vec<_>>();
        phrase.push_str(" with ");
        phrase.push_str(&join_with_and(&keyword_names));
    }
    phrase.push_str(". It's still a land.");
    Some(phrase)
}

fn join_with_and(words: &[String]) -> String {
    match words {
        [only] => only.clone(),
        [first, second] => format!("{first} and {second}"),
        [.., last] => format!("{}, and {last}", words[..words.len() - 1].join(", ")),
        [] => String::new(),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::land_characteristics_phrase;
    use crate::GrantedKeyword;

    pub(in crate::rules_text) fn assert_land_animation_text_keeps_colors_stats_keywords_and_land_type()
     {
        assert_eq!(
            land_characteristics_phrase(
                "Elemental",
                None,
                4,
                4,
                &[GrantedKeyword::Reach, GrantedKeyword::Haste],
            ),
            Some(
                " is a 4/4 Elemental creature with reach and haste. It's still a land.".to_owned()
            ),
        );
        assert_eq!(
            land_characteristics_phrase("Elemental", Some(16), 6, 4, &[]),
            Some(" is a 6/4 green Elemental creature. It's still a land.".to_owned()),
        );
    }
}
