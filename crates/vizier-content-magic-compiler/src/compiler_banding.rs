use crate::ability_spec::{activated_effects, static_effect_ast};
use crate::{
    AbilityAst, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword, ManaColor,
    PermanentType, StaticControllerScope, StaticObjectRelation, StaticPermanentSelector,
    TargetSpecPredicate,
};

pub(super) fn legendary_bands_selector(color: ManaColor) -> StaticPermanentSelector {
    let mut selector = source_selector();
    selector.object_relation = StaticObjectRelation::Any;
    selector.permanent_types = vec![PermanentType::Creature];
    selector.controller = StaticControllerScope::SourceController;
    selector.color = Some(color);
    selector.supertype = Some(crate::Supertype::Legendary);
    selector
}

pub(super) fn grant_legendary_bands(
    selector: StaticPermanentSelector,
) -> (AbilityAst, &'static str, &'static str) {
    (
        static_effect_ast(EffectSpec::StaticPowerToughness {
            power: 0,
            toughness: 0,
            selector,
            keyword: Some(GrantedKeyword::BandsWithOtherLegendary),
        }),
        "static.grant_bands_with_other_legendary",
        "continuous.static_keyword",
    )
}

pub(super) fn source_bands_with_other() -> AbilityAst {
    static_effect_ast(EffectSpec::StaticPowerToughness {
        power: 0,
        toughness: 0,
        selector: source_selector(),
        keyword: Some(GrantedKeyword::BandsWithOther),
    })
}

pub(super) fn remove_banding_abilities(
    activation: crate::ActivationSpec,
    banding: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let keywords = [
        GrantedKeyword::Banding,
        GrantedKeyword::BandsWithOther,
        GrantedKeyword::BandsWithOtherLegendary,
    ];
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(
                TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            )],
            keywords[usize::from(!banding)..]
                .iter()
                .copied()
                .map(|keyword| EffectSpec::RemoveKeyword {
                    keyword,
                    recipient: EffectRecipient::Target,
                })
                .collect(),
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.target_remove_keyword_set_eot",
        "continuous.remove_banding_abilities",
    )
}

fn source_selector() -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: Vec::new(),
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        with_counter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::Source,
    }
}
