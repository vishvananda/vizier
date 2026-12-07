use crate::{
    AbilityAst, EffectSpec, StaticControllerScope, StaticObjectRelation, StaticPermanentEffect,
    StaticPermanentSelector,
};

pub(crate) fn all_graveyard_land_abilities() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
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
                object_relation: StaticObjectRelation::Source,
            },
            effects: vec![StaticPermanentEffect::GrantActivatedAbilitiesFromLandCardsInGraveyards],
        }),
        "static.source_graveyard_land_activated_abilities",
        "continuous.grant_activated_abilities",
    )
}
