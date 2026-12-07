//! Static conspire grants compose the existing selector and ability-grant owners.
use crate::{AbilityAst, StaticControllerScope, StaticObjectRelation, StaticPermanentSelector};

pub(crate) fn conspire_grant(
    filter: vizier_content_magic::SpellGrantFilter,
) -> (AbilityAst, &'static str, &'static str) {
    let (granted, granted_syntax, granted_mechanic) = crate::compiler_conspire::conspire();
    (
        AbilityAst::StaticGrantAbility {
            condition: None,
            selector: StaticPermanentSelector {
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
                object_relation: StaticObjectRelation::SpellsCastBySourceController(filter),
            },
            granted: Box::new(granted),
            granted_syntax,
            granted_mechanic,
            granted_ability_ordinal: 0,
        },
        "static.conspire_grant",
        "continuous.grant_ability",
    )
}

/// Reuse the spell-domain selector and non-intrinsic companion for Rebound.
pub(crate) fn rebound_grant() -> (AbilityAst, &'static str, &'static str) {
    let (mut grant, _, _) =
        conspire_grant(vizier_content_magic::SpellGrantFilter::InstantOrSorcery);
    let (rebound, syntax, mechanic) = crate::compiler_rebound::rebound();
    if let AbilityAst::StaticGrantAbility {
        granted,
        granted_syntax,
        granted_mechanic,
        ..
    } = &mut grant
    {
        **granted = rebound;
        *granted_syntax = syntax;
        *granted_mechanic = mechanic;
    }
    (grant, "static.rebound_grant", "continuous.grant_ability")
}

#[cfg(test)]
#[path = "compiler_conspire_grant_tests.rs"]
pub(crate) mod tests;
