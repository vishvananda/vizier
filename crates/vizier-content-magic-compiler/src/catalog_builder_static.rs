//! Compile static contributions in their shared catalog owner.
use super::static_selector_definition;
use crate::{
    AbilitySpec, CatalogError, EffectSpec, ProgramId, SemanticRegistries, StaticContribution,
    StaticPermanentEffect, StaticPermanentSelector,
};

pub(super) fn static_contributions(
    spec: &AbilitySpec,
    program: ProgramId,
    continuous_programs: &[ProgramId],
    registries: &SemanticRegistries,
) -> Result<Vec<StaticContribution>, CatalogError> {
    // Resolution-scoped selections create captured effects, never persistent static hooks.
    if spec.kind != crate::AbilityKind::Static && spec.duration.is_some() {
        return Ok(Vec::new());
    }
    let contributions = spec
        .effects
        .iter()
        .filter_map(|effect| {
            let (effect, condition) = match effect {
                EffectSpec::Conditional {
                    condition,
                    effect,
                    otherwise: None,
                } => (effect.as_ref(), Some(condition)),
                effect => (effect, None),
            };
            if let EffectSpec::StaticSelectedPermanentEffects { selector, effects } = effect
                && condition.is_none()
                && selector == &crate::compiler_static_selected::global_creature_selector()
                && !effects.is_empty()
                && effects
                    .iter()
                    .all(|effect| matches!(effect, StaticPermanentEffect::RemoveKeyword(_)))
            {
                return None;
            }
            if matches!(
                effect,
                EffectSpec::StaticSelectedPermanentEffects { effects, .. }
                    if effects == &[StaticPermanentEffect::GrantChosenLandTypeLandwalk]
                        || effects
                            == &[StaticPermanentEffect::GrantChosenSnowLandTypeLandwalk]
            ) {
                return None;
            }
            let selector = match effect {
                EffectSpec::StaticPowerToughness { selector, .. }
                | EffectSpec::Primitive(
                    crate::EffectPrimitive::ScaleCharacteristics { selector, .. }
                    | crate::EffectPrimitive::ScaleCharacteristicsByCounters { selector, .. },
                )
                | EffectSpec::DistinctLandTypePowerToughness { selector, .. }
                | EffectSpec::StaticGrantAbility { selector, .. }
                | EffectSpec::StaticControl { selector }
                | EffectSpec::StaticBasicLandType { selector, .. }
                | EffectSpec::BasicLandManaReplacement { selector, .. }
                | EffectSpec::StaticAttachedChosenBasicLandType { selector }
                | EffectSpec::StaticAnimateBasicLand { selector, .. }
                | EffectSpec::StaticAnimateNoncreatureArtifactManaValue { selector, .. }
                | EffectSpec::StaticRemoveAllAbilities { selector, .. }
                | EffectSpec::StaticSelectedPermanentEffects { selector, .. }
                | EffectSpec::StaticAttachedProtectionFromColor { selector, .. }
                | EffectSpec::StaticAttachedBlockableOnlyByWalls { selector }
                | EffectSpec::StaticAttachedMustBeBlockedByAllAble { selector, .. }
                | EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn {
                    selector: Some(selector),
                }
                | EffectSpec::StaticAttachedCanAttackAsThoughHaste { selector, .. }
                | EffectSpec::StaticAttachedPowerToughnessHalfControllerBasicLands {
                    selector,
                    ..
                } => Some(selector.clone()),
                _ => None,
            };
            let source_selector = StaticPermanentSelector {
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
            };
            let selector = if matches!(effect, EffectSpec::ActivatedAbilitiesFromCards(_)) {
                Some(source_selector.clone())
            } else if selector.is_some() {
                selector
            } else if condition.is_some()
                && matches!(
                    effect,
                    EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics { .. })
                )
                || matches!(
                    effect,
                    EffectSpec::StaticEffectDiscardMayTopdeck(
                        crate::StaticRuleEffect::MustBeBlockedIfAble
                    )
                )
            {
                Some(source_selector)
            } else {
                None
            }?;
            Some((selector, condition))
        })
        .collect::<Vec<_>>();
    let distinct_programs = (contributions.len() == continuous_programs.len() + 1)
        .then(|| std::iter::once(program).chain(continuous_programs.iter().copied()));
    contributions
        .into_iter()
        .zip(
            distinct_programs
                .into_iter()
                .flatten()
                .chain(std::iter::repeat(program)),
        )
        .map(|((selector, condition), program)| {
            Ok(StaticContribution {
                program,
                layer: None,
                condition: condition
                    .map(|condition| {
                        crate::compiler_permanent_condition::lower(registries, condition)
                    })
                    .transpose()?,
                selector: static_selector_definition(registries, &selector)?,
            })
        })
        .collect()
}
