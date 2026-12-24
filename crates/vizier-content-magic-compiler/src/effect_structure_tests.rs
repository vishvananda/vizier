use super::*;
use crate::{
    AbilitySpec, GrantedKeyword, ObjectSetSelector, ObjectSetTapHistory, PermanentType,
    ResolutionNumberExpression, ResolutionSubgameDefinition, SubgameDeckSource,
    SubgameResultPlayers, TokenSpec,
};

fn selector() -> ObjectSetSelector {
    ObjectSetSelector {
        color: None,
        color_negated: false,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![PermanentType::Land],
        controller: None,
        owner: None,
        required_subtypes: vec!["Forest".to_owned()],
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    }
}

#[test]
fn nested_fallback_and_aftermath_contribute_all_semantic_references() {
    let token = TokenSpec {
        mana_cost: None,
        entry_mode: crate::TokenEntryMode::Standard,
        transform_into: None,
        name: "Insect".to_owned(),
        copy_target: false,
        colors: Vec::new(),
        supertypes: Vec::new(),
        permanent_types: vec![PermanentType::Creature],
        subtypes: vec!["Insect".to_owned()],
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
    };
    let effect = EffectSpec::PlaySubgame {
        definition: ResolutionSubgameDefinition {
            decks: SubgameDeckSource::Libraries,
            result_players: SubgameResultPlayers::Nonwinners,
        },
        aftermath: Box::new(EffectSpec::SacrificeObjectSet {
            selector: selector(),
            count: Some(1),
            otherwise: vec![EffectSpec::CreateToken {
                count: ResolutionNumberExpression::Constant(1),
                token: token.clone(),
            }],
        }),
    };
    let spec = AbilitySpec::from_ast(&crate::ability_spec::spell_effects(
        Vec::new(),
        vec![effect],
        None,
    ));

    assert_eq!(spec.referenced_tokens().collect::<Vec<_>>(), vec![&token]);
    assert!(
        spec.referenced_keywords()
            .any(|keyword| keyword == GrantedKeyword::Flying)
    );
    let types = spec.referenced_permanent_types().collect::<Vec<_>>();
    assert!(types.contains(&PermanentType::Land));
    assert!(types.contains(&PermanentType::Creature));
    let subtypes = spec.referenced_subtypes().collect::<Vec<_>>();
    assert!(subtypes.contains(&"Forest"));
    assert!(subtypes.contains(&"Insect"));
}
