//! Basic land subtypes stand alone as nouns in sacrifice costs.
use super::{RulesTextToken, TermCase};
use crate::{DefinitionCatalog, TargetPredicate};

pub(super) fn phrase(
    catalog: &DefinitionCatalog,
    predicate: &TargetPredicate,
) -> Option<Vec<RulesTextToken>> {
    if let TargetPredicate::ObjectMatching {
        domain: crate::TargetObjectDomain::Permanent,
        predicate: vizier_rules::ObjectPredicate::Subtype(0),
        inputs,
    } = predicate
    {
        let [crate::TargetPredicateInput::Subtype(subtype)] = inputs.as_slice() else {
            return None;
        };
        return noun(catalog, *subtype);
    }
    let TargetPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller: crate::TargetControllerRelation::Any,
        owner: crate::TargetOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons,
    } = predicate
    else {
        return None;
    };
    if !required_types.is_empty()
        || !required_supertypes.is_empty()
        || !required_keywords.is_empty()
        || !required_colors.is_empty()
        || !excluded_types.is_empty()
        || !excluded_colors.is_empty()
        || !excluded_supertypes.is_empty()
        || !excluded_subtypes.is_empty()
        || !excluded_keywords.is_empty()
        || !comparisons.is_empty()
    {
        return None;
    }
    let [subtype] = required_subtypes.as_slice() else {
        return None;
    };
    noun(catalog, *subtype)
}

fn noun(catalog: &DefinitionCatalog, subtype: crate::SubtypeId) -> Option<Vec<RulesTextToken>> {
    let name = &catalog.registries.subtypes.get(subtype)?.external_id;
    ["Plains", "Island", "Swamp", "Mountain", "Forest"]
        .contains(&name.as_str())
        .then(|| vec![RulesTextToken::Subtype(subtype, TermCase::Canonical)])
}
