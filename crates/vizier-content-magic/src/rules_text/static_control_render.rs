use crate::{DefinitionCatalog, StaticOperation, StaticSelectorDefinition};

use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use super::static_subject;
#[path = "static_control_chosen_color_render.rs"]
mod chosen_color;

pub(super) fn render_protection_operation(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    operation: &StaticOperation,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    match operation {
        StaticOperation::ProtectionFromColor {
            color,
            source_attachment_exempt,
        } => render_protection(catalog, selector, *color, *source_attachment_exempt),
        StaticOperation::ProtectionFromChosenColor {
            source_attachment_exempt,
        } => chosen_color::render(catalog, selector, *source_attachment_exempt),
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "protection operation",
        )),
    }
}

#[path = "static_control_attached_types_render.rs"]
mod attached_types;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(rendered) = attached_types::render(catalog, selector) {
        return Ok(rendered);
    }
    let (subject, _) = static_subject(catalog, selector, false)?;
    let mut output = TokenBuilder::default();
    output.text("You control ");
    output.extend(subject);
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_protection(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    color: crate::ManaColor,
    source_attachment_exempt: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    if selector.is_some() {
        let (subject, singular) = static_subject(catalog, selector, true)?;
        output.extend(subject);
        output.text(if singular {
            " has protection from "
        } else {
            " have protection from "
        });
    } else {
        output.text("Protection from ");
    }
    output.token(RulesTextToken::Color(color, TermCase::Lowercase));
    if selector.is_some() || source_attachment_exempt {
        output.text(".");
    }
    if source_attachment_exempt {
        output.text(" This effect doesn't remove this Aura.");
    }
    Ok(output.finish())
}
