//! Max speed grants an ordinary ability while its controller's speed is four.
use crate::{AbilityAst, EffectCondition, EffectSpec, StaticPermanentSelector};

pub(super) fn grant(
    (mut granted, syntax, mechanic): (AbilityAst, &'static str, &'static str),
) -> Option<(AbilityAst, &'static str, &'static str)> {
    match &mut granted {
        AbilityAst::StaticEffects { effects, .. } => {
            // Static modifiers already have one conditional-contribution owner.
            if !effects
                .iter()
                .all(|effect| matches!(effect, EffectSpec::StaticPowerToughness { .. }))
            {
                return None;
            }
            for effect in effects {
                *effect = crate::compiler_permanent_condition::wrap_static_effect(
                    effect.clone(),
                    Some(EffectCondition::SourceControllerMaxSpeed),
                );
            }
            Some((granted, syntax, mechanic))
        }
        AbilityAst::ActivatedEffects { .. } | AbilityAst::TriggeredEffects { .. } => Some((
            AbilityAst::StaticGrantAbility {
                condition: Some(EffectCondition::SourceControllerMaxSpeed),
                selector: StaticPermanentSelector {
                    permanent_types: Vec::new(),
                    excluded_permanent_types: Vec::new(),
                    subtypes: Vec::new(),
                    supertype: None,
                    color: None,
                    color_negated: false,
                    controller: crate::StaticControllerScope::Any,
                    tapped: None,
                    source_tapped: None,
                    with_counter: None,
                    attacking: false,
                    blocking: false,
                    object_relation: crate::StaticObjectRelation::Source,
                },
                granted: Box::new(granted),
                granted_syntax: syntax,
                granted_mechanic: mechanic,
                granted_ability_ordinal: 0,
            },
            "static.max_speed_grant_ability",
            "continuous.grant_ability",
        )),
        _ => None,
    }
}

/// Lower into the same condition lane as other player-owned static conditions.
pub(super) fn lower_condition(
    condition: &EffectCondition,
    negated: bool,
) -> Option<crate::PermanentSetCondition> {
    matches!(condition, EffectCondition::SourceControllerMaxSpeed).then(|| {
        crate::PermanentSetCondition {
            negated,
            quantifier: crate::PermanentSetQuantifier::SourceControllerMaxSpeed,
            predicate: crate::PermanentSetPredicate::default(),
        }
    })
}
