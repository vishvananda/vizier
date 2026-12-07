use crate::{
    AbilityAst, EffectDuration, EffectRecipient, EffectSpec, PermanentType, StaticControllerScope,
    StaticObjectRelation, StaticPermanentEffect, StaticPermanentSelector,
    TargetSpecControllerRelation, TargetSpecOwnerRelation, TargetSpecPredicate,
    ZoneMoveDestination,
};

pub(crate) fn chosen_snow_landwalk_with_delayed_return(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    let granted =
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
                object_relation: StaticObjectRelation::Source,
            },
            effects: vec![StaticPermanentEffect::GrantChosenSnowLandTypeLandwalk],
        });
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: vec![crate::ability_spec::one(
                TargetSpecPredicate::PermanentCharacteristics {
                    required_types: vec![PermanentType::Creature],
                    required_subtypes: Vec::new(),
                    required_keywords: Vec::new(),
                    required_colors: Vec::new(),
                    required_supertypes: Vec::new(),
                    excluded_types: Vec::new(),
                    excluded_colors: Vec::new(),
                    excluded_supertypes: Vec::new(),
                    excluded_subtypes: Vec::new(),
                    excluded_keywords: Vec::new(),
                    controller: TargetSpecControllerRelation::SourceController,
                    owner: TargetSpecOwnerRelation::Any,
                    nontoken: false,
                    attacking: None,
                    exclude_source: false,
                    comparisons: Vec::new(),
                },
            )],
            mode_choice: None,
            effects: vec![
                EffectSpec::ScalarValueChoice(crate::compiler_value_choice::target_land_type()),
                EffectSpec::GiveAbility {
                    recipient: EffectRecipient::Target,
                    granted: Box::new(granted),
                    granted_syntax: "keyword.snow_landwalk_chosen_land_type",
                    granted_mechanic: "combat.snow_landwalk_chosen_land_type",
                    granted_ability_ordinal: 0,
                },
                EffectSpec::ScheduleEffect {
                    unless_paid: None,
                    boundary: vizier_rules::ScheduleBoundaryKind::any(
                        vizier_rules::ScheduleStep::End,
                    ),
                    effect: crate::ScheduledPayload::Resolve(Box::new(EffectSpec::Primitive(
                        crate::EffectPrimitive::MoveTarget(ZoneMoveDestination::OwnerHand.into()),
                    ))),
                },
            ],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "activated.choose_snow_landwalk_and_return",
        "combat.snow_landwalk_and_delayed_return",
    )
}
