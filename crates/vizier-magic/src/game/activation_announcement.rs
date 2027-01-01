//! Shared interpretation of declared activated-ability programs and captures.
use crate::state::{ObjectReference, StackChoices, TypedValue};

pub(in crate::game) fn resolution_captures(
    definition: &vizier_content_magic::AbilityDefinition,
    source: &ObjectReference,
    choices: &StackChoices,
) -> Option<Vec<TypedValue>> {
    definition
        .resolution_objects
        .iter()
        .map(|tracked| {
            let object = match tracked {
                vizier_content_magic::ResolutionObjectDefinition::Source => source.clone(),
                vizier_content_magic::ResolutionObjectDefinition::TargetGroup(group) => {
                    let selected = choices
                        .target_groups
                        .iter()
                        .find(|selected| selected.restriction.0 == u32::from(*group))?;
                    let [crate::state::TargetRef::Object(object)] = selected.targets.as_slice()
                    else {
                        return None;
                    };
                    ObjectReference::Live(*object)
                }
            };
            Some(TypedValue::Object(object))
        })
        .collect()
}

pub(in crate::game) fn resolution_program(
    ability: &vizier_content_magic::AbilityDefinition,
    choices: &StackChoices,
) -> Option<vizier_content_magic::ProgramId> {
    choices
        .modes
        .first()
        .and_then(|selected| {
            ability.mode_choice.as_ref().and_then(|choice| {
                choice
                    .modes
                    .iter()
                    .find(|mode| mode.ordinal == selected.0)
                    .map(|mode| mode.program)
            })
        })
        .or(ability.programs.resolution)
}

/// The color words of an ability, as one color mask. One to four literal
/// colors in a continuous contribution are spelled with color words, which
/// are public words of the ability. An activation or a trigger keeps the words
/// of its source, so a later substitution does not reach it (rules 113.7a and
/// 612).
pub(in crate::game) fn color_words(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: &vizier_content_magic::AbilityDefinition,
) -> Option<u8> {
    if ability.mode_choice.is_some() {
        return None;
    }
    let mut sets = ability.programs.continuous.iter().filter_map(|id| {
        if let Ok(
            vizier_content_magic::StaticOperation::SetColorSet(mask)
            | vizier_content_magic::StaticOperation::GrantActivatedAbilitiesFromPermanent {
                spend_color: Some(mask),
                ..
            }
            | vizier_content_magic::StaticOperation::AddColorSet(mask),
        ) = vizier_content_magic::decode_static_operation(catalog.program(*id)?)
        {
            Some(mask)
        } else {
            None
        }
    });
    let words = sets.next()?;
    (spells_color_words(words) && sets.next().is_none()).then_some(words)
}

/// "Colorless" and "all colors" name no color word, so a text change leaves
/// them as they are (rule 612.2).
pub(in crate::game) const fn spells_color_words(mask: u8) -> bool {
    mask != 0 && mask != 0b1_1111
}

/// The colors of a color mask in the order white, blue, black, red, green.
pub(in crate::game) fn resolved_colors(mask: u8) -> impl Iterator<Item = crate::state::Color> {
    crate::state::Color::ALL
        .into_iter()
        .filter(move |color| mask & super::text_words::color_to_mana(*color).runtime_bit() != 0)
}

/// The color words that the activation captured, as one set.
pub(in crate::game) fn captured_color_words(
    captured: &[TypedValue],
) -> Option<vizier_content_magic::ColorSet> {
    let mut words = vizier_content_magic::ColorSet::default();
    for value in captured {
        if let TypedValue::Color(color) = value {
            words.insert(super::text_words::color_to_mana(*color));
        }
    }
    (words.bits() != 0).then_some(words)
}

/// The words a trigger stores as it is put on the stack. Without a text change
/// of its source they are the printed words, and it stores nothing.
pub(in crate::game) fn trigger_color_words(
    query: crate::game::query::RulesQuery<'_>,
    ability: vizier_content_magic::AbilityDefId,
    source: &ObjectReference,
) -> impl Iterator<Item = TypedValue> {
    let catalog = query.pack.catalog();
    catalog
        .ability(ability)
        .and_then(|definition| color_words(catalog, definition))
        .map(|printed| {
            let substitutions = super::text_words::ability_substitutions(query, source, ability);
            (
                printed,
                super::text_words::color_bits(printed, &substitutions),
            )
        })
        .filter(|(printed, now)| printed != now)
        .into_iter()
        .flat_map(|(_, now)| resolved_colors(now).map(TypedValue::Color))
}

/// The captures of an ability, and the color words that follow them.
pub(in crate::game) fn split_color_words<'a>(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: &vizier_content_magic::AbilityDefinition,
    captured: &'a [TypedValue],
) -> (&'a [TypedValue], &'a [TypedValue]) {
    let words = color_words(catalog, ability).map_or(0, |_| {
        captured
            .iter()
            .rev()
            .take_while(|value| matches!(value, TypedValue::Color(_)))
            .count()
    });
    captured.split_at(captured.len() - words)
}

/// An ability holds some color word for each word it prints, or fewer after
/// a text change made two words one, in color order.
pub(in crate::game) fn valid_color_words(words: &[crate::state::Color], printed: u8) -> bool {
    !words.is_empty()
        && u32::try_from(words.len()).is_ok_and(|count| count <= printed.count_ones())
        && words.windows(2).all(|pair| pair[0] < pair[1])
}
