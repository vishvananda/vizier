//! Count ability words dispatch before ordinary static rendering drops their labels.
use super::super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
type Renderer = fn(
    &DefinitionCatalog,
    AbilitySource<'_>,
    &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind>;
pub(super) fn renderer(mechanic: &str) -> Option<Renderer> {
    if mechanic.starts_with("chroma.") {
        Some(super::super::chroma_render::render)
    } else if mechanic.starts_with("mana_symbols.") {
        Some(super::super::chroma_render::render_unlabelled)
    } else if mechanic.starts_with("vivid.") {
        Some(super::vivid::render)
    } else {
        None
    }
}
