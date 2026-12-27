//! Render ordered entry declarations and restricted color domains.
use super::super::fragments::{TokenBuilder, object_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilitySource, DefinitionCatalog};

pub(super) fn render_entry_values(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    choices: &[crate::EntryValueKind],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if choices == [crate::EntryValueKind::ControllingOpponent] {
        return Ok(render_new_controller(catalog, face));
    }
    if choices.len() == 2 && choices[0] == choices[1] {
        let text = match choices[0] {
            crate::EntryValueKind::Opponent => "two opponents",
            crate::EntryValueKind::Color => "two colors",
            crate::EntryValueKind::ColorExceptWhite => "two colors other than white",
            crate::EntryValueKind::ColorExceptBlue => "two colors other than blue",
            crate::EntryValueKind::ColorExceptBlack => "two colors other than black",
            crate::EntryValueKind::ColorExceptRed => "two colors other than red",
            crate::EntryValueKind::ColorExceptGreen => "two colors other than green",

            crate::EntryValueKind::BasicLandType => "two basic land types",
            crate::EntryValueKind::CreatureType => "two creature types",
            crate::EntryValueKind::CardType => "two card types",
            crate::EntryValueKind::Player => "two players",
            crate::EntryValueKind::Listed(_) => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one listed type choice",
                ));
            }
            crate::EntryValueKind::CardName(_) => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one card name choice",
                ));
            }
            crate::EntryValueKind::ControllingOpponent => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one choice of the new controller",
                ));
            }
            crate::EntryValueKind::Parity => {
                return Err(RulesTextErrorKind::InvalidProgramShape("one parity choice"));
            }
            crate::EntryValueKind::OtherCreature => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one chosen creature",
                ));
            }
            crate::EntryValueKind::LookedAtOpponent => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one look at a hand",
                ));
            }
            // The two words of one choice are one entry question.
            crate::EntryValueKind::AnchorWords { .. } => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one anchor word choice",
                ));
            }
        };
        return Ok(render_entry_choice(catalog, face, text));
    }
    let terms = choices
        .iter()
        .map(|choice| match choice {
            crate::EntryValueKind::Player => "a player".to_owned(),
            crate::EntryValueKind::AnchorWords { first, second } => {
                format!("{} or {}", first.printed(), second.printed())
            }
            crate::EntryValueKind::Opponent => "an opponent".to_owned(),
            crate::EntryValueKind::Color => "a color".to_owned(),
            crate::EntryValueKind::ColorExceptWhite => "a color other than white".to_owned(),
            crate::EntryValueKind::ColorExceptBlue => "a color other than blue".to_owned(),
            crate::EntryValueKind::ColorExceptBlack => "a color other than black".to_owned(),
            crate::EntryValueKind::ColorExceptRed => "a color other than red".to_owned(),
            crate::EntryValueKind::ColorExceptGreen => "a color other than green".to_owned(),
            crate::EntryValueKind::BasicLandType => "a basic land type".to_owned(),
            crate::EntryValueKind::CreatureType => "a creature type".to_owned(),
            crate::EntryValueKind::CardType => "a card type".to_owned(),
            crate::EntryValueKind::Listed(list) => listed(*list),
            crate::EntryValueKind::CardName(restriction) => restriction.printed().to_owned(),
            crate::EntryValueKind::ControllingOpponent => "an opponent of your choice".to_owned(),
            crate::EntryValueKind::Parity => "odd or even".to_owned(),
            crate::EntryValueKind::OtherCreature => "another creature you control".to_owned(),
            crate::EntryValueKind::LookedAtOpponent => {
                "an opponent whose hand you look at".to_owned()
            }
        })
        .collect::<Vec<_>>();
    let Some((last, leading)) = terms.split_last() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "nonempty entry choices",
        ));
    };
    let text = match leading {
        [] => last.clone(),
        [first] => format!("{first} and {last}"),
        _ => format!("{}, and {last}", leading.join(", ")),
    };
    Ok(render_entry_choice(catalog, face, &text))
}

/// "This enters under the control of an opponent of your choice."
fn render_new_controller(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" enters under the control of an opponent of your choice.");
    output.finish()
}

fn render_entry_choice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    choice: &str,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("As ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, choose ");
    output.text(choice);
    output.text(".");
    output.finish()
}

/// The words of a listed type choice. A creature type keeps its capital.
pub(super) fn listed(list: vizier_rules::ListedTypes) -> String {
    if list == vizier_rules::ListedTypes::NoncreatureCardTypes {
        return "a card type other than creature".to_owned();
    }
    let words = list
        .words()
        .iter()
        .map(|word| {
            if matches!(
                list.quality(),
                crate::EntryValueKind::CardType | crate::EntryValueKind::Color
            ) {
                word.to_ascii_lowercase()
            } else {
                (*word).to_owned()
            }
        })
        .collect::<Vec<_>>();
    words
        .split_last()
        .map_or_else(String::new, |(last, leading)| match leading {
            [first] => format!("{first} or {last}"),
            leading => format!("{}, or {last}", leading.join(", ")),
        })
}
