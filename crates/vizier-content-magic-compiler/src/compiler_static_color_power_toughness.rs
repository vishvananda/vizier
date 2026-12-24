use crate::StaticObjectRelation;
use crate::{ManaColor, PermanentType, StaticControllerScope, StaticPermanentSelector};

fn creature_selector(color: ManaColor, color_negated: bool) -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: vec![PermanentType::Creature],
        type_match: crate::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: Some(color),
        color_negated,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::Any,
        predicate: None,
    }
}

#[cfg(test)]
#[path = "compiler_static_color_power_toughness_tests.rs"]
pub(crate) mod tests;
