//! Which catalog row admits a text recipe of a player's view.
//!
//! A token has no face row (rule 111.1). Its permanent carries the face index 0,
//! or 1 for its back face, which in a match pack names no row and in a whole
//! pack names an unrelated card.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{DefinitionCatalog, TokenDefId};

use crate::{MagicView, VisiblePermanentDefinition, VisibleTextRecipe};

/// What the view says of the object that a recipe describes.
#[derive(Clone, Copy)]
pub(super) enum Shown {
    Card,
    Token(TokenDefId),
    /// The view names no card and no token for it: an ability whose source
    /// is a token or has left.
    NoCard,
}

pub(super) fn shown(view: &MagicView, handle: u64) -> Shown {
    if let Some(permanent) = view.battlefield.iter().find(|row| row.handle == handle) {
        return match permanent.definition {
            VisiblePermanentDefinition::Card(_) | VisiblePermanentDefinition::FaceDown => {
                Shown::Card
            }
            VisiblePermanentDefinition::Token(token) => Shown::Token(token),
        };
    }
    let names_card = view.stack.iter().any(|row| {
        row.handle == handle && (row.definition.is_some() || row.source_definition.is_some())
    });
    if names_card {
        Shown::Card
    } else {
        Shown::NoCard
    }
}

pub(super) fn valid_text_recipe(
    catalog: &DefinitionCatalog,
    recipe: &VisibleTextRecipe,
    shown: Shown,
) -> bool {
    let row = match shown {
        Shown::Card => catalog.face(recipe.face).is_some(),
        Shown::Token(token) => catalog.token(token).is_some(),
        Shown::NoCard => {
            catalog.face(recipe.face).is_some() || VisibleTextRecipe::is_token_face(recipe.face)
        }
    };
    row && catalog
        .registries
        .card_names
        .get(recipe.effective_name)
        .is_some()
        && recipe
            .abilities
            .iter()
            .all(|item| catalog.ability(item.ability).is_some())
        && recipe
            .keywords
            .iter()
            .all(|item| catalog.registries.keywords.get(item.keyword).is_some())
}
