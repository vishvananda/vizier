//! Fabricate is a source-entry keyword, not a modal spell or an entry replacement.
use crate::{AbilityKind, AbilitySpec, EffectSpec, PermanentType, TokenEntryMode, TokenSpec};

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
        loyalty: None,
        keywords: Vec::new(),
        abilities: Vec::new(),
        abilities_as_sentence: false,
        ability_identities: std::collections::BTreeMap::default(),
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
        named_card: false,
        size_at_creation: [false; 2],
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
