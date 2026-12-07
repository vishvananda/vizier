use crate::ability_spec::activated_effects;
use crate::{AbilityAst, EffectDuration, EffectSpec};

#[cfg(test)]
#[path = "compiler_activated_object_set_pump/tests.rs"]
pub(crate) mod tests;

pub(crate) fn object_set_pump(
    activation: crate::ActivationSpec,
    values: [crate::NumberExpr; 2],
    selector: Option<crate::ObjectSetSelector>,
    attacking: bool,
    blocking: bool,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                    changes: crate::CharacteristicValues {
                        values,
                        keys: std::marker::PhantomData,
                    },
                    selection: crate::MagicCharacteristicSetSelection {
                        color: None,
                        attacking,
                        blocking,
                        exclude_source: false,
                        selector,
                        relation: crate::MagicCharacteristicSetRelation::Any,
                    },
                    scale_by_count: false,
                    rider: None,
                },
            )],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.object_set_pump_eot",
        "continuous.object_set_power_toughness_until_end_of_turn",
    )
}

pub(crate) fn source_controller_creatures() -> crate::ObjectSetSelector {
    crate::ObjectSetSelector {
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
    }
}

pub(crate) fn other_subtype_creatures(subtype: &str) -> crate::ObjectSetSelector {
    crate::ObjectSetSelector {
        color: None,
        color_negated: false,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![crate::PermanentType::Creature],
        controller: None,
        owner: None,
        required_subtypes: vec![subtype.to_owned()],
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: true,
    }
}
