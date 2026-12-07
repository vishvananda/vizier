//! A single temporary-exile instruction, whose duration may already have ended.
pub(crate) fn target_predicate(
    s: crate::StaticPermanentSelector,
) -> Option<crate::TargetSpecPredicate> {
    use crate::{StaticControllerScope, StaticObjectRelation, TargetSpecControllerRelation};
    // The static selector's two single-valued combat fields cannot encode
    // blocking alone in the generic target predicate.
    if s.blocking || s.tapped.is_some() {
        return None;
    }
    if s.excluded_permanent_types.is_empty()
        && s.subtypes.is_empty()
        && s.supertype.is_none()
        && s.color.is_none()
        && (s.controller == StaticControllerScope::Any || s.permanent_types.len() > 1)
        && !s.attacking
        && s.object_relation == StaticObjectRelation::Any
        && !s.permanent_types.is_empty()
    {
        // Static selectors match any listed type; characteristics targets require
        // every listed type. Keep the disjunction in the typed union predicates.
        return Some(match s.controller {
            StaticControllerScope::Any => {
                crate::TargetSpecPredicate::PermanentTypes(s.permanent_types)
            }
            StaticControllerScope::SourceController => {
                crate::TargetSpecPredicate::SourceControllerPermanentTypes(s.permanent_types)
            }
            StaticControllerScope::OpponentOfSourceController => {
                crate::TargetSpecPredicate::OpponentPermanentTypes(s.permanent_types)
            }
            StaticControllerScope::EnchantedPlayer => return None,
        });
    }
    // These target fields are conjunctions, unlike the static selector lists.
    // Refuse constrained unions rather than silently changing their meaning.
    if s.permanent_types.len() > 1 || s.subtypes.len() > 1 {
        return None;
    }
    Some(crate::TargetSpecPredicate::PermanentCharacteristics {
        required_types: s.permanent_types,
        required_subtypes: s.subtypes,
        required_supertypes: s
            .supertype
            .map(|kind| kind.oracle_name().to_owned())
            .into_iter()
            .collect(),
        required_keywords: Vec::new(),
        required_colors: s.color.filter(|_| !s.color_negated).into_iter().collect(),
        excluded_types: s.excluded_permanent_types,
        excluded_colors: s.color.filter(|_| s.color_negated).into_iter().collect(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: match s.controller {
            StaticControllerScope::EnchantedPlayer => return None,
            StaticControllerScope::Any => TargetSpecControllerRelation::Any,
            StaticControllerScope::SourceController => {
                TargetSpecControllerRelation::SourceController
            }
            StaticControllerScope::OpponentOfSourceController => {
                TargetSpecControllerRelation::OpponentOfSourceController
            }
        },
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: s.attacking.then_some(true),
        exclude_source: s.object_relation == StaticObjectRelation::OtherThanSource,
        comparisons: Vec::new(),
    })
}

#[cfg(test)]
#[path = "source_exile_tests.rs"]
pub(crate) mod tests;
