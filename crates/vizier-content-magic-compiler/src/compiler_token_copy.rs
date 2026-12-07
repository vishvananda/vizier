use crate::{TokenEntryMode, TokenSpec};

pub(crate) fn creature_copy_token() -> TokenSpec {
    TokenSpec {
        mana_cost: None,
        entry_mode: TokenEntryMode::Standard,
        transform_into: None,
        name: "Copy Token".to_owned(),
        copy_target: true,
        colors: Vec::new(),
        supertypes: Vec::new(),
        permanent_types: vec![crate::PermanentType::Creature],
        subtypes: Vec::new(),
        power: 0,
        toughness: 0,
        keywords: Vec::new(),
        abilities: Vec::new(),
        abilities_as_sentence: false,
        self_reference_is_creature: false,
    }
}
