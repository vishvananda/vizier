//! Afterlife is the existing source-death trigger followed by token creation.
use crate::{
    AbilityAst, EffectSpec, GrantedKeyword, ManaColor, PermanentType, ResolutionNumberExpression,
    TokenEntryMode, TokenSpec,
};

pub(super) fn afterlife(amount: u32) -> (AbilityAst, &'static str, &'static str) {
    let token = TokenSpec {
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
        keywords: vec![GrantedKeyword::Flying],
        abilities: Vec::new(),
        abilities_as_sentence: false,
        self_reference_is_creature: false,
    };
    (
        crate::compiler_triggers::source_death_trigger_ast(EffectSpec::CreateToken {
            count: ResolutionNumberExpression::Constant(i64::from(amount)),
            token,
        }),
        "keyword.afterlife",
        "keyword.afterlife",
    )
}

#[cfg(test)]
pub(crate) mod tests;
