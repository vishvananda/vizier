use crate::{
    AbilityAst, AbilityZone, CombatCountSpec, EffectDuration, EffectRecipient, EffectSpec,
    ManaColor, NumberExpr, PermanentType, ResolutionPaymentCostSpec, ResolutionPaymentSpec,
    SourceTapCondition, StaticControllerScope, StaticPermanentSelector, TargetSpecPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerSubject,
};

/// Construct intrinsic Rampage for Oracle and structured source adapters.
#[must_use]
pub fn rampage_keyword(amount: i64) -> Option<AbilityAst> {
    (amount > 0).then(|| AbilityAst::StaticGrantAbility {
        condition: None,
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
        granted: Box::new(rampage_ability(amount)),
        granted_syntax: "trigger.rampage",
        granted_mechanic: "trigger.rampage",
        granted_ability_ordinal: 0,
    })
}

pub(crate) fn source_blocks_keyword_pump(
    keyword: crate::GrantedKeyword,
    power: NumberExpr,
    toughness: NumberExpr,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast_with_duration(
            TriggerSpec {
                event: crate::TriggerEventKind::CombatBlock,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: Some(TargetSpecPredicate::PermanentCharacteristics {
                    required_types: vec![PermanentType::Creature],
                    required_supertypes: Vec::new(),
                    required_subtypes: Vec::new(),
                    required_keywords: vec![keyword],
                    required_colors: Vec::new(),
                    excluded_types: Vec::new(),
                    excluded_colors: Vec::new(),
                    excluded_supertypes: Vec::new(),
                    excluded_subtypes: Vec::new(),
                    excluded_keywords: Vec::new(),
                    controller: crate::TargetSpecControllerRelation::Any,
                    owner: crate::TargetSpecOwnerRelation::Any,
                    nontoken: false,
                    attacking: None,
                    exclude_source: false,
                    comparisons: Vec::new(),
                }),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::CombatBlocker,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::Pump {
                power,
                toughness,
                recipient: EffectRecipient::Source,
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "trigger.source_blocks_keyword_pump",
        "continuous.source_power_toughness_until_end_of_turn",
    )
}

pub(crate) fn blocked_count_pump(
    power: i64,
    toughness: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                observation_condition: None,
                event: crate::TriggerEventKind::BecomesBlocked,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::CombatCountPowerToughness {
                power: NumberExpr::Constant(power),
                toughness: NumberExpr::Constant(toughness),
                count: CombatCountSpec::BlockersBeyondFirst,
                recipient: EffectRecipient::Source,
            }],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "trigger.blocked_count_pump",
        "combat.blocked_count_pump",
    )
}

pub(crate) fn rampage_ability(amount: i64) -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            observation_condition: None,
            event: crate::TriggerEventKind::BecomesBlocked,
            additional_events: Vec::new(),
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::CombatCountPowerToughness {
            power: NumberExpr::Constant(amount),
            toughness: NumberExpr::Constant(amount),
            count: CombatCountSpec::BlockersBeyondFirst,
            recipient: EffectRecipient::Source,
        }],
        duration: Some(EffectDuration::UntilEndOfTurn),
    }
}

pub(crate) fn source_combat_block_pump(power: NumberExpr, toughness: NumberExpr) -> AbilityAst {
    super::blocked_pump::source_pump(
        TriggerEventKind::BecomesBlocking,
        vec![TriggerEventKind::BecomesBlocked],
        power,
        toughness,
    )
}

pub(crate) fn source_combat_block_first_strike(
    cost: crate::ManaCostExpr,
) -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::ability_spec::trigger_ast_with_targets(
        TriggerSpec {
            event: TriggerEventKind::BecomesBlocking,
            additional_events: vec![TriggerEventKind::BecomesBlocked],
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
            resolution_payment: Some(ResolutionPaymentSpec {
                cost: ResolutionPaymentCostSpec::Fixed(cost),
                payer: TriggerPlayer::AbilityController,
                effect_on: crate::ResolutionPaymentOutcome::Paid,
                repetition: crate::ResolutionPaymentRepetition::Once,
                preparation_effects: Vec::new(),
                alternate_effects: vec![EffectSpec::RelatedObjectsGainKeyword {
                    keyword: crate::GrantedKeyword::FirstStrike,
                    selector: crate::RelatedObjectSetSelector {
                        subject: EffectRecipient::Source,
                        relation: crate::ObjectRelationKind::CombatOpponent,
                        filters: Vec::new(),
                    },
                }],
            }),
            resolution_sacrifice: None,
        },
        Vec::new(),
        vec![EffectSpec::GrantKeyword {
            keyword: crate::GrantedKeyword::FirstStrike,
            recipient: EffectRecipient::Source,
        }],
    );
    if let AbilityAst::TriggeredEffects { duration, .. } = &mut ast {
        *duration = Some(EffectDuration::UntilEndOfTurn);
    }
    (
        ast,
        "trigger.source_combat_block_first_strike_payment",
        "combat.first_strike_optional_payment",
    )
}

pub(crate) fn combat_delayed_keyword(
    cost: crate::ManaCostExpr,
    keyword: crate::GrantedKeyword,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::StepOrPhase,
                step: Some(crate::TriggerStep::BeginningOfCombat),
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: Some(ResolutionPaymentSpec {
                    cost: ResolutionPaymentCostSpec::Fixed(cost),
                    payer: TriggerPlayer::AbilityController,
                    effect_on: crate::ResolutionPaymentOutcome::Declined,
                    repetition: crate::ResolutionPaymentRepetition::Once,
                    preparation_effects: Vec::new(),
                    alternate_effects: Vec::new(),
                }),
                resolution_sacrifice: None,
            },
            vec![EffectSpec::DelayedTrigger {
                event: TriggerEventKind::BecomesBlocking,
                effect: Box::new(EffectSpec::RelatedObjectsGainKeyword {
                    keyword,
                    selector: crate::RelatedObjectSetSelector {
                        subject: EffectRecipient::Source,
                        relation: crate::ObjectRelationKind::CombatOpponent,
                        filters: Vec::new(),
                    },
                }),
            }],
        ),
        "trigger.beginning_combat_delayed_keyword",
        "combat.delayed_related_keyword",
    )
}

pub(crate) fn filtered_block_pump(
    filter: TargetSpecPredicate,
    power: NumberExpr,
    toughness: NumberExpr,
    syntax: &'static str,
    mechanic: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast_with_duration(
            TriggerSpec {
                event: TriggerEventKind::BecomesBlocking,
                additional_events: vec![TriggerEventKind::BecomesBlocked],
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: Some(filter),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::Pump {
                power,
                toughness,
                recipient: EffectRecipient::Source,
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        syntax,
        mechanic,
    )
}

pub(crate) fn source_dies_destroy_related() -> AbilityAst {
    super::source_death_trigger_ast(EffectSpec::DestroyRelatedObjects {
        selector: crate::RelatedObjectSetSelector {
            subject: crate::EffectRecipient::Source,
            relation: crate::ObjectRelationKind::CombatOpponent,
            filters: Vec::new(),
        },
        regeneration_allowed: false,
    })
}

pub(crate) fn combat_relation_delayed_destroy(
    subject: TriggerSubject,
    object_filter: TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: crate::TriggerEventKind::CombatBlock,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: Some(object_filter),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::CreateDelayedDestroy],
        ),
        "trigger.combat_relation_delayed_destroy",
        "trigger.combat_block_delayed_destroy",
    )
}

pub(crate) fn regeneration_prohibition() -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: crate::TriggerEventKind::CombatBlock,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Creature,
                ])),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::CantBeRegeneratedUntilEndOfTurn],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "trigger.combat_relation_regeneration_prohibition",
        "trigger.combat_relation_regeneration_prohibition",
    )
}

pub(crate) fn damaged_combat_pump(
    power: i64,
    toughness: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::ability_spec::trigger_ast(
        TriggerSpec {
            event: crate::TriggerEventKind::CombatBlock,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: Some(TargetSpecPredicate::CreatureDealtDamageThisTurn),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        vec![
            EffectSpec::Pump {
                power: crate::NumberExpr::Constant(power),
                toughness: crate::NumberExpr::Constant(toughness),
                recipient: EffectRecipient::Source,
            },
            EffectSpec::GrantKeyword {
                keyword: crate::GrantedKeyword::Trample,
                recipient: EffectRecipient::Source,
            },
        ],
    );
    if let AbilityAst::TriggeredEffects { duration, .. } = &mut ast {
        *duration = Some(EffectDuration::UntilEndOfTurn);
    }
    (
        ast,
        "trigger.combat_relation_pump_keyword",
        "trigger.combat_block_pump_keyword",
    )
}

/// A single color keeps the established one-color spelling so that every
/// authored color filter has exactly one typed representation.
pub(crate) fn color_predicate(mut colors: Vec<ManaColor>) -> TargetSpecPredicate {
    if colors.len() == 1 {
        TargetSpecPredicate::PermanentColor(colors.remove(0))
    } else {
        TargetSpecPredicate::PermanentColors(colors)
    }
}

#[cfg(test)]
pub(super) fn assert_blue_black_combat_pump_contract() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c0b1","name":"Generic Color Combat Pump","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Kavu","oracle_text":"Whenever this creature blocks or becomes blocked by one or more blue and/or black creatures, this creature gets +3/+3 until end of turn.","power":"2","toughness":"2"}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset)
        .expect("generic blue-or-black combat pump compiles");
    let ability = &card.abilities[0];
    assert_eq!(
        ability.syntax_form,
        "trigger.source_combat_block_color_pump"
    );
    assert_eq!(
        ability.mechanic_id,
        "modify.source_power_toughness_combat_color_eot"
    );
    assert!(matches!(
        &ability.ast,
        AbilityAst::TriggeredEffects { trigger, effects, duration, .. }
            if trigger.event == TriggerEventKind::BecomesBlocking
                && trigger.additional_events == [TriggerEventKind::BecomesBlocked]
                && trigger.subject == TriggerSubject::Source
                && trigger.object_filter == Some(TargetSpecPredicate::PermanentColors(
                    vec![ManaColor::Blue, ManaColor::Black]
                ))
                && *duration == Some(EffectDuration::UntilEndOfTurn)
                && effects.as_slice() == [EffectSpec::Pump {
                    power: crate::NumberExpr::Constant(3),
                    toughness: crate::NumberExpr::Constant(3),
                    recipient: EffectRecipient::Source,
                }]
    ));
    let linked_ruleset =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &linked_ruleset).expect("catalog");
    crate::catalog_ability_shapes(&catalog).expect("artifact-valid combat pump");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(
        rendered.errors.is_empty(),
        "render errors: {:#?}",
        rendered.errors
    );
    assert_eq!(
        rendered.plain_text(&catalog).expect("rendered rules text"),
        "Whenever this creature blocks or becomes blocked by one or more blue and/or black creatures, this creature gets +3/+3 until end of turn."
    );
}
