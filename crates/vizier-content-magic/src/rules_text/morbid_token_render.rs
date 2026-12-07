//! Select the token renderer for a Morbid ability from its typed definition.
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render_body(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let is_clue = ability
        .token_definitions
        .first()
        .and_then(|token_id| catalog.token(*token_id))
        .is_some_and(|token| {
            super::investigate_render::is_clue(catalog, token)
                && token.power.is_none()
                && token.toughness.is_none()
        });
    let mut ordinary = ability.clone();
    ordinary.trigger = None;
    if is_clue {
        super::investigate_render::render(catalog, face, &ordinary)
    } else {
        super::misc_render::render_token_creation(catalog, face, &ordinary)
    }
}
