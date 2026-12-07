use vizier_core::Hash256;

use crate::{GrantedKeyword, ManaColor, PermanentType, TokenSpec};

/// Cold-path definition identity. Keep characteristic ordering stable for
/// existing keyword-only tokens; bodies use canonical typed semantics.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TokenKey {
    transform_into: Option<Box<TokenKey>>,
    name: String,
    copy_target: bool,
    colors: Vec<ManaColor>,
    supertypes: Vec<String>,
    permanent_types: Vec<PermanentType>,
    subtypes: Vec<String>,
    power: i64,
    toughness: i64,
    keywords: Vec<GrantedKeyword>,
    abilities: Vec<Hash256>,
    abilities_as_sentence: bool,
    self_reference_is_creature: bool,
}

impl TokenKey {
    pub(crate) fn new(token: &TokenSpec) -> Self {
        Self {
            transform_into: token.transform_into.as_deref().map(Self::new).map(Box::new),
            name: token.name.clone(),
            copy_target: token.copy_target,
            colors: token.colors.clone(),
            supertypes: token.supertypes.clone(),
            permanent_types: token.permanent_types.clone(),
            subtypes: token.subtypes.clone(),
            power: token.power,
            toughness: token.toughness,
            keywords: token.keywords.clone(),
            abilities: token
                .abilities
                .iter()
                .map(crate::hash::ability_ast_hash)
                .collect(),
            abilities_as_sentence: token.abilities_as_sentence,
            self_reference_is_creature: token.self_reference_is_creature,
        }
    }
}

/// Entering tapped or attacking is a creation instruction, not a copiable
/// characteristic of the token definition shared by its different creators.
pub(crate) fn definition_spec(token: &TokenSpec) -> TokenSpec {
    let mut definition = token.clone();
    definition.entry_mode = crate::TokenEntryMode::Standard;
    if let Some(back) = &token.transform_into {
        definition.transform_into = Some(Box::new(definition_spec(back)));
    }
    definition
}
