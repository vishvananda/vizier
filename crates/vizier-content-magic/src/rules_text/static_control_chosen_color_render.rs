use crate::{DefinitionCatalog, StaticSelectorDefinition};

use super::super::super::fragments::TokenBuilder;
use super::super::super::token::{RulesTextErrorKind, RulesTextToken};
use super::static_subject;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    source_attachment_exempt: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    if let Some(selector) = selector {
        let (subject, singular) = static_subject(catalog, Some(selector), true)?;
        output.extend(subject);
        output.text(if singular {
            " has protection from the chosen color"
        } else {
            " have protection from the chosen color"
        });
    } else {
        output.text("Protection from the chosen color");
    }
    if selector.is_some() || source_attachment_exempt {
        output.text(".");
    }
    if source_attachment_exempt {
        output.text(" This effect doesn't remove this Aura.");
    }
    Ok(output.finish())
}
