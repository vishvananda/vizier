//! Afterlife is the existing source-death trigger followed by token creation.
use crate::{GrantedKeyword, ManaColor, PermanentType, TokenEntryMode, TokenSpec};
pub(super) fn spirit() -> TokenSpec {
    TokenSpec {
        transform_into: None,
        entry_mode: TokenEntryMode::Standard,
        name: "Spirit Token".to_owned(),
        mana_cost: None,
        copy_target: false,
        colors: vec![ManaColor::White, ManaColor::Black],
        supertypes: Vec::new(),
        permanent_types: vec![PermanentType::Creature],
        subtypes: vec!["Spirit".to_owned()],
        power: 1,
        toughness: 1,
        loyalty: None,
        keywords: vec![GrantedKeyword::Flying],
        abilities: Vec::new(),
        abilities_as_sentence: false,
        ability_identities: std::collections::BTreeMap::default(),
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
        named_card: false,
        size_at_creation: [false; 2],
    }
}

#[cfg(test)]
pub(crate) mod tests;
