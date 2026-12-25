//! Compile static contributions in their shared catalog owner.
use super::static_selector_definition_deferred;
use crate::{
    AbilitySpec, CatalogError, EffectSpec, ProgramId, SemanticRegistries, StaticContribution,
    StaticPermanentEffect, StaticPermanentSelector,
};

pub(super) fn contribution_selectors(
    spec: &AbilitySpec,
) -> Vec<(StaticPermanentSelector, Option<&crate::EffectCondition>)> {
    if spec.kind != crate::AbilityKind::Static && spec.duration.is_some() {
        return Vec::new();
    }
    spec.effects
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
            let selector = effect.static_selector().cloned();
            let source_selector = StaticPermanentSelector {
                permanent_types: Vec::new(),
                type_match: crate::StaticTypeMatch::Any,
                excluded_permanent_types: Vec::new(),
                subtypes: Vec::new(),
                supertype: None,
                color: None,
                color_negated: false,
                controller: crate::StaticControllerScope::Any,
                tapped: None,
                source_tapped: None,
                object_filter: None,
                attacking: false,
                blocking: false,
                object_relation: crate::StaticObjectRelation::Source,
                predicate: None,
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
        .collect()
}

pub(super) fn static_contributions(
    spec: &AbilitySpec,
    program: ProgramId,
    continuous_programs: &[ProgramId],
    condition_program: Option<ProgramId>,
    registries: &SemanticRegistries,
) -> Result<Vec<StaticContribution>, CatalogError> {
    let contributions = contribution_selectors(spec);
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
                value: None,
                program,
                layer: None,
                condition: condition
                    .map(|condition| {
                        crate::compiler_permanent_condition::lower_static(
                            registries,
                            condition,
                            condition_program,
                        )
                    })
                    .transpose()?,
                selector: static_selector_definition_deferred(registries, &selector)?,
            })
        })
        .collect()
}
