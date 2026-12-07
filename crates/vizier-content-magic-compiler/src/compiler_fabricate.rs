//! Fabricate is a source-entry keyword, not a modal spell or an entry replacement.
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, EffectSpec, PermanentType, TokenEntryMode, TokenSpec,
};

pub(super) fn fabricate(amount: i64) -> Option<(AbilityAst, &'static str, &'static str)> {
    if !(0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&amount) {
        return None;
    }
    Some((
        crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![EffectSpec::Fabricate {
                amount,
                token: servo(),
            }],
        ),
        "keyword.fabricate",
        "keyword.fabricate",
    ))
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    let [EffectSpec::Fabricate { amount, token }] = spec.effects.as_slice() else {
        return None;
    };
    (spec.kind == AbilityKind::Triggered && spec.targets.is_empty() && *token == servo())
        .then_some(())?;
    vizier_content_magic::fabricate_program::program(*amount)
}

fn servo() -> TokenSpec {
    TokenSpec {
        transform_into: None,
        entry_mode: TokenEntryMode::Standard,
        name: "Servo Token".to_owned(),
        mana_cost: None,
        copy_target: false,
        colors: Vec::new(),
        supertypes: Vec::new(),
        permanent_types: vec![PermanentType::Artifact, PermanentType::Creature],
        subtypes: vec!["Servo".to_owned()],
        power: 1,
        toughness: 1,
        keywords: Vec::new(),
        abilities: Vec::new(),
        abilities_as_sentence: false,
        self_reference_is_creature: false,
    }
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Fabricate { amount, token } = effect else {
        return false;
    };
    hash.bytes(b"fabricate-v1");
    crate::hash::hash_token_spec(
        hash,
        &crate::ResolutionNumberExpression::Constant(*amount),
        token,
    );
    true
}
