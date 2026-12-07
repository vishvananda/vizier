use crate::{
    AbilityAst, BasicLandType, EffectSpec, PermanentType, StaticControllerScope,
    StaticPermanentEffect, StaticPermanentSelector,
};

pub(crate) fn attack_unless_sacrifices_basic_lands(
    count: u16,
    basic_land_type: BasicLandType,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: StaticPermanentSelector {
                permanent_types: vec![PermanentType::Creature],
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
                object_relation: crate::StaticObjectRelation::Source,
            },
            effects: vec![
                StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesBasicLands {
                    count,
                    basic_land_type,
                },
            ],
        }),
        "static.attack_unless_sacrifices_basic_lands",
        "combat.attack_sacrifice_basic_lands",
    )
}
