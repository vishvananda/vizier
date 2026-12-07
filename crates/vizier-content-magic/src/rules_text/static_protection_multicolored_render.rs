use crate::{DefinitionCatalog, StaticSelectorDefinition};

use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use super::static_subject;

fn render(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    source_attachment_exempt: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    if selector.is_some() {
        let (subject, singular) = static_subject(catalog, selector, true)?;
        output.extend(subject);
        output.text(if singular {
            " has protection from multicolored."
        } else {
            " have protection from multicolored."
        });
    } else {
        output.text("Protection from multicolored");
        if source_attachment_exempt {
            output.text(".");
        }
    }
    if source_attachment_exempt {
        output.text(" This effect doesn't remove this Aura.");
    }
    Ok(output.finish())
}

pub(super) fn render_operation(
    catalog: &DefinitionCatalog,
    contribution: Option<&crate::StaticContribution>,
    operation: &crate::StaticOperation,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let selector = contribution.map(|value| &value.selector);
    match operation {
        crate::StaticOperation::ProtectionFromColor {
            color,
            source_attachment_exempt,
        } => {
            super::control::render_protection(catalog, selector, *color, *source_attachment_exempt)
        }
        crate::StaticOperation::ProtectionFromMulticolored {
            source_attachment_exempt,
        } => render(catalog, selector, *source_attachment_exempt),
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "protection contribution",
        )),
    }
}
