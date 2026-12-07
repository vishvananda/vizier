//! Render ordered entry declarations and restricted color domains.
use super::super::fragments::{TokenBuilder, object_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilitySource, DefinitionCatalog};

pub(super) fn render_entry_values(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    choices: &[crate::EntryValueKind],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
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
        };
        return Ok(render_entry_choice(catalog, face, text));
    }
    let terms = choices
        .iter()
        .map(|choice| match choice {
            crate::EntryValueKind::Opponent => "an opponent",
            crate::EntryValueKind::Color => "a color",
            crate::EntryValueKind::ColorExceptWhite => "a color other than white",
            crate::EntryValueKind::ColorExceptBlue => "a color other than blue",
            crate::EntryValueKind::ColorExceptBlack => "a color other than black",
            crate::EntryValueKind::ColorExceptRed => "a color other than red",
            crate::EntryValueKind::ColorExceptGreen => "a color other than green",

            crate::EntryValueKind::BasicLandType => "a basic land type",
            crate::EntryValueKind::CreatureType => "a creature type",
            crate::EntryValueKind::CardType => "a card type",
        })
        .collect::<Vec<_>>();
    let Some((last, leading)) = terms.split_last() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "nonempty entry choices",
        ));
    };
    let text = match leading {
        [] => (*last).to_owned(),
        [first] => format!("{first} and {last}"),
        _ => format!("{}, and {last}", leading.join(", ")),
    };
    Ok(render_entry_choice(catalog, face, &text))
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
