use std::fmt::Write as _;
use vizier_core::Hash256;

use crate::{GrantedKeyword, ManaColor, PermanentType, TokenSpec};

/// Cold-path definition identity. Keep characteristic ordering stable for
/// existing keyword-only tokens; bodies use canonical typed semantics.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each field is one printed property"
)]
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
    loyalty: Option<i64>,
    keywords: Vec<GrantedKeyword>,
    abilities: Vec<Hash256>,
    ability_identities: Vec<(usize, Hash256)>,
    abilities_as_sentence: bool,
    self_reference_is_creature: bool,
    copy_changes: Vec<vizier_content_magic::token_copy_program::CopyChange>,
    size_at_creation: [bool; 2],
    named_card: bool,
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
            loyalty: token.loyalty,
            keywords: token.keywords.clone(),
            abilities: token
                .abilities
                .iter()
                .map(crate::hash::ability_ast_hash)
                .collect(),
            ability_identities: token
                .ability_identities
                .iter()
                .map(|(ordinal, identity)| (*ordinal, *identity))
                .collect(),
            abilities_as_sentence: token.abilities_as_sentence,
            self_reference_is_creature: token.self_reference_is_creature,
            copy_changes: token.copy_changes.clone(),
            size_at_creation: token.size_at_creation,
            named_card: token.named_card,
        }
    }
}

/// The ID ledger's owner name for a token definition. It states the whole
/// definition, so a token whose definition changes takes a new ID.
pub(crate) fn ledger_owner(token: &TokenSpec) -> String {
    // The named card owns the definition, as its own rows.
    if token.named_card {
        return format!("token:named:{}", token.name);
    }
    let mut hash = vizier_core::CanonicalHasher::new(b"vizier-token-ledger-owner-v1");
    crate::hash::hash_token_definition(&mut hash, token);
    crate::hash::hash_token_identities(&mut hash, token);
    // The definition hash leaves these out, for the back face too.
    for face in std::iter::successors(Some(token), |face| face.transform_into.as_deref()) {
        hash.bool(face.abilities_as_sentence);
        hash.bool(face.self_reference_is_creature);
        for size in face.size_at_creation {
            hash.bool(size);
        }
    }
    let mut owner = String::from("token:");
    for byte in hash.finish().0 {
        write!(owner, "{byte:02x}").expect("a String takes every write");
    }
    owner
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
