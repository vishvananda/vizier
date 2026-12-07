use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec, ManaColor, PermanentType};

pub(crate) fn object_set_spell(
    selection: crate::MagicCharacteristicSetSelection,
    values: [crate::NumberExpr; 2],
    keyword: Option<crate::GrantedKeyword>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![object_set_effect(selection, values, keyword)],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "spell.object_set_pump_eot",
        "continuous.object_set_power_toughness_until_end_of_turn",
    )
}

pub(crate) fn object_set_effect(
    selection: crate::MagicCharacteristicSetSelection,
    values: [crate::NumberExpr; 2],
    keyword: Option<crate::GrantedKeyword>,
) -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
        changes: crate::CharacteristicValues {
            values,
            keys: std::marker::PhantomData,
        },
        selection,
        scale_by_count: false,
        rider: keyword,
    })
}

pub(crate) fn color_selector(
    color: ManaColor,
    negated: bool,
    controller: Option<EffectRecipient>,
) -> crate::ObjectSetSelector {
    crate::ObjectSetSelector {
        color: Some(crate::PermanentSetColor::Constant(color)),
        color_negated: negated,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![PermanentType::Creature],
        controller,
        owner: None,
        required_subtypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    }
}

pub(crate) fn opponents_creatures_selector() -> crate::ObjectSetSelector {
    crate::ObjectSetSelector {
        color: None,
        color_negated: false,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![PermanentType::Creature],
        controller: Some(EffectRecipient::OpponentsOfAbilityController),
        owner: None,
        required_subtypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    }
}

pub(crate) fn target_pump(
    target: crate::TargetSpecPredicate,
    power: crate::NumberExpr,
    toughness: crate::NumberExpr,
    keyword: Option<crate::GrantedKeyword>,
    duration: EffectDuration,
) -> (AbilityAst, &'static str, &'static str) {
    let mechanic = if keyword.is_some() {
        "continuous.target_power_toughness_and_keyword_until_end_of_turn"
    } else {
        "modify.power_toughness_eot"
    };
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(target)],
            {
                let mut effects = vec![EffectSpec::Pump {
                    power,
                    toughness,
                    recipient: EffectRecipient::Target,
                }];
                if let Some(keyword) = keyword {
                    effects.push(EffectSpec::GrantKeyword {
                        keyword,
                        recipient: EffectRecipient::Target,
                    });
                }
                effects
            },
            Some(duration),
        ),
        if keyword.is_some() {
            "spell.pump_and_keyword_eot"
        } else {
            "spell.pump_eot"
        },
        mechanic,
    )
}

pub(crate) fn controlled_keyword_pair(
    keywords: [crate::GrantedKeyword; 2],
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            controlled_keyword_pair_effects(keywords),
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "spell.object_set_keyword_pair_eot",
        "continuous.object_set_keyword_pair_until_end_of_turn",
    )
}

pub(crate) fn controlled_keyword_pair_effects(
    keywords: [crate::GrantedKeyword; 2],
) -> Vec<EffectSpec> {
    let mut selector = opponents_creatures_selector();
    selector.controller = Some(EffectRecipient::AbilityController);
    keywords
        .map(|keyword| {
            EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                changes: crate::CharacteristicValues {
                    values: [
                        crate::NumberExpr::Constant(0),
                        crate::NumberExpr::Constant(0),
                    ],
                    keys: std::marker::PhantomData,
                },
                selection: crate::MagicCharacteristicSetSelection {
                    color: None,
                    attacking: false,
                    blocking: false,
                    exclude_source: false,
                    selector: Some(selector.clone()),
                    relation: crate::MagicCharacteristicSetRelation::Any,
                },
                scale_by_count: false,
                rider: Some(keyword),
            })
        })
        .to_vec()
}
