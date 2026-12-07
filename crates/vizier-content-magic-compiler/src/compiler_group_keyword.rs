//! Keyword-only set changes reuse the existing combined characteristic effect.
use crate::{
    AbilityAst, ActivationSpec, EffectDuration, EffectPrimitive, EffectSpec, GrantedKeyword,
    NumberExpr,
};

pub(super) fn grant_to_controlled_creatures(
    activation: ActivationSpec,
    keyword: GrantedKeyword,
) -> (AbilityAst, &'static str, &'static str) {
    let selector = crate::ObjectSetSelector {
        color: None,
        color_negated: false,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![crate::PermanentType::Creature],
        controller: Some(crate::EffectRecipient::AbilityController),
        owner: None,
        required_subtypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    };
    (
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::Primitive(
                EffectPrimitive::ModifyCharacteristicsOfSet {
                    changes: crate::CharacteristicValues {
                        values: [NumberExpr::Constant(0), NumberExpr::Constant(0)],
                        keys: std::marker::PhantomData,
                    },
                    selection: crate::MagicCharacteristicSetSelection {
                        color: None,
                        attacking: false,
                        blocking: false,
                        exclude_source: false,
                        selector: Some(selector),
                        relation: crate::MagicCharacteristicSetRelation::Any,
                    },
                    scale_by_count: false,
                    rider: Some(keyword),
                },
            )],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.object_set_keyword_eot",
        "continuous.object_set_keyword_until_end_of_turn",
    )
}
