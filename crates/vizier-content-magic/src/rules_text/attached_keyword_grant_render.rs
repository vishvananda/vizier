//! Unquoted attached keywords and restrictions, decoded from their granted IR.
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, StaticContribution, StaticObjectRelation,
};

use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    contribution: &StaticContribution,
    granted: &AbilityDefinition,
    subject: Option<&str>,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if contribution.selector.object_relation != StaticObjectRelation::AttachedToSource {
        return Ok(None);
    }
    let mut output = TokenBuilder::default();
    if let Some(subject) = subject {
        output.text(subject);
    } else {
        output.extend(
            super::static_render::static_subject(catalog, Some(&contribution.selector), true)?.0,
        );
    }
    if crate::decode_block_only_flying(catalog, granted) {
        output.text(" can block only creatures with flying.");
    } else if let Ok(mut ward) = super::ward_render::render(catalog, face, granted) {
        if let Some(RulesTextToken::Text(text)) = ward.first_mut() {
            *text = text.replacen("Ward", "ward", 1);
        }
        output.text(" has ");
        let punctuated =
            matches!(ward.last(), Some(RulesTextToken::Text(text)) if text.ends_with('.'));
        output.extend(ward);
        if !punctuated {
            output.text(".");
        }
    } else {
        return Ok(None);
    }
    Ok(Some(output.finish()))
}
