//! Format the typed choice and its fixed private inspection.
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate, TermCase};

use super::super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, append_card_type_list,
    append_permanent_types_phrase, indefinite_article_for_text, number,
};
use super::super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};
use super::super::trigger_render::append_simple_trigger_prefix;
use super::ProgramDecoder;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    if let Some(trigger) = &ability.trigger {
        if trigger.event == crate::TriggerEventKind::DayNightChanged {
            super::super::day_change_render::append_prefix(&mut output, ability)?;
        } else {
            append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?;
        }
        output.text(", ");
    } else if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    let body = render_body(catalog, ability, decoder.program, ability.trigger.is_none())?.ok_or(
        RulesTextErrorKind::InvalidProgramShape("inspected library selection"),
    )?;
    output.extend(body);
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(in crate::rules_text) fn render_body(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    program: &vizier_rules::Program,
    capitalized: bool,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    use crate::inspected_library_hand::Remainder;
    let Some((count, remainder)) = crate::inspected_library_hand::decode(program) else {
        return Ok(None);
    };
    let choice = crate::inspected_library_hand::choice(ability).ok_or(
        RulesTextErrorKind::InvalidProgramShape("inspected library eligibility"),
    )?;
    let mut output = TokenBuilder::default();
    output.text(if capitalized {
        "Look at the top "
    } else {
        "look at the top "
    });
    output.token(number(i64::from(count), NumberStyle::Word));
    output.text(if count == 1 { " card" } else { " cards" });
    output.text(" of your library. ");
    let unfiltered = matches!(&choice.predicate,
        TargetPredicate::SourceControllerZoneCards { card_types, .. } if card_types.is_empty());
    if choice.minimum == 1 && unfiltered && !choice.reveal {
        output.text(if count == 1 {
            "Put it"
        } else {
            "Put one of them"
        });
    } else {
        output.text(match (choice.minimum, choice.reveal) {
            (0, true) => "You may reveal ",
            (0, false) => "You may put ",
            (_, true) => "Reveal ",
            (_, false) => "Put ",
        });
        let selection = selection(catalog, &choice.predicate)?;
        output.text(indefinite_article_for_text(
            &selection[0].plain_text(catalog)?,
        ));
        output.extend(selection);
        output.text(if count == 1 {
            " from there"
        } else {
            " from among them"
        });
        if choice.reveal {
            output.text(" and put it");
        }
    }
    output.text(" into your hand. Put the rest ");
    output.text(match remainder {
        Remainder::RandomBottom => "on the bottom of your library in a random order.",
        Remainder::ChosenBottom => "on the bottom of your library in any order.",
        Remainder::Graveyard(()) => "into your graveyard.",
    });
    Ok(Some(output.finish()))
}

fn selection(
    catalog: &DefinitionCatalog,
    predicate: &TargetPredicate,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    use TargetPredicate::{
        SourceControllerZoneCards, SourceControllerZoneCardsWithAnySubtype,
        SourceControllerZoneCardsWithColors, SourceControllerZoneCardsWithTypesAndManaValue,
        ZoneCards,
    };

    let mut output = TokenBuilder::default();
    match predicate {
        SourceControllerZoneCards { card_types, .. } if card_types.is_empty() => {
            output.text("card");
            return Ok(output.finish());
        }
        SourceControllerZoneCards { card_types, .. }
        | SourceControllerZoneCardsWithTypesAndManaValue { card_types, .. } => {
            append_card_type_list(&mut output, card_types, "or");
        }
        ZoneCards {
            card_types,
            required_supertypes,
            required_subtypes,
            ..
        } => {
            for supertype in required_supertypes {
                let entry = catalog.registries.supertypes.get(*supertype).ok_or(
                    RulesTextErrorKind::InvalidProgramShape("registered selection supertype"),
                )?;
                output.text(entry.external_id.to_ascii_lowercase());
                output.text(" ");
            }
            for subtype in required_subtypes {
                output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
                output.text(" ");
            }
            append_permanent_types_phrase(catalog, &mut output, card_types);
        }
        SourceControllerZoneCardsWithAnySubtype { subtypes, .. } => {
            for (index, subtype) in subtypes.iter().enumerate() {
                if index != 0 {
                    let separator = match (subtypes.len(), index + 1 == subtypes.len()) {
                        (2, _) => " or ",
                        (_, true) => ", or ",
                        (_, false) => ", ",
                    };
                    output.text(separator);
                }
                output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
            }
        }
        SourceControllerZoneCardsWithColors {
            card_types, colors, ..
        } => {
            for (index, color) in colors.iter().enumerate() {
                if index != 0 {
                    output.text(" or ");
                }
                output.token(RulesTextToken::Color(*color, TermCase::Lowercase));
            }
            if !card_types.is_empty() {
                output.text(" ");
                append_card_type_list(&mut output, card_types, "or");
            }
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "inspected library card filter",
            ));
        }
    }
    if output.as_slice().is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "nonempty inspected library card filter",
        ));
    }
    output.text(" card");
    if let SourceControllerZoneCardsWithTypesAndManaValue {
        maximum_mana_value, ..
    } = predicate
    {
        output.text(" with mana value ");
        output.token(number(i64::from(*maximum_mana_value), NumberStyle::Digits));
        output.text(" or less");
    }
    Ok(output.finish())
}
