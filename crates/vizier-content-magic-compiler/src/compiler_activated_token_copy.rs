use crate::{AbilityAst, EffectSpec, TokenEntryMode, TokenSpec};
use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};

pub(crate) fn source_copy(
    activation: crate::ActivationSpec,
    additional: Vec<crate::AdditionalCostSpec>,
    keyword: crate::GrantedKeyword,
) -> (AbilityAst, &'static str, &'static str) {
    let ast = AbilityAst::ActivatedEffects {
        activation,
        additional_costs: additional,
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::TokenCopyWithKeywordException {
            token: TokenSpec {
                mana_cost: None,
                transform_into: None,
                entry_mode: TokenEntryMode::Standard,
                name: "Copy Token".to_owned(),
                copy_target: true,
                colors: Vec::new(),
                supertypes: Vec::new(),
                permanent_types: vec![crate::PermanentType::Creature],
                subtypes: Vec::new(),
                power: 0,
                toughness: 0,
                keywords: vec![keyword],
                abilities: Vec::new(),
                abilities_as_sentence: false,
                self_reference_is_creature: true,
            },
            keyword,
            loses_soulbond: false,
            boundary: ScheduleBoundaryKind::any(ScheduleStep::End),
        }],
        duration: None,
    };
    (
        ast,
        "activated.create_copy_token_until_end_step",
        "object.activated_copy_token_until_end_step",
    )
}

#[cfg(test)]
#[path = "compiler_activated_token_copy_tests.rs"]
pub(crate) mod tests;
