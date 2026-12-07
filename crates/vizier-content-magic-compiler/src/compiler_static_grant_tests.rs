#[path = "compiler_static_subtype_roundtrip_tests.rs"]
mod subtype_roundtrip;

use crate::{AbilityAst, EffectSpec, ReminderPolicy, RulesTextRenderer, StaticPermanentSelector};

fn a_chosen_color_plurality_condition_compiles_into_a_buff_and_a_state_trigger() {
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000613","name":"Generic Call to Arms","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment","oracle_text":"As this enchantment enters, choose a color and an opponent.\nWhite creatures get +1/+1 as long as the chosen color is the most common color among nontoken permanents the chosen player controls but isn't tied for most common.\nWhen the chosen color isn't the most common color among nontoken permanents the chosen player controls or is tied for most common, sacrifice this enchantment."}"#;
    let compiled = crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
        .expect("Call to Arms compiles");
    assert_eq!(compiled.abilities.len(), 3);
    let static_effect = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.ast,
                AbilityAst::StaticEffects { ref effects, .. }
                    if matches!(effects.as_slice(), [EffectSpec::Conditional { condition, .. }]
                        if matches!(condition, crate::EffectCondition::ChosenColorIsUniqueMostCommonNontokenColor))
            )
        })
        .expect("conditional buff");
    assert!(matches!(
        static_effect.ast,
        AbilityAst::StaticEffects { ref effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::Conditional { .. }])
    ));
    let trigger = compiled
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .expect("state trigger");
    assert!(matches!(
        trigger.spec.trigger.as_ref().and_then(|value| value.observation_condition.as_ref()),
        Some(crate::TriggerObservationCondition::PermanentSet(crate::EffectCondition::Not(inner)))
            if matches!(inner.as_ref(), crate::EffectCondition::ChosenColorIsUniqueMostCommonNontokenColor)
    ));
}

fn a_colored_attack_cost_compiles_into_a_typed_selected_permanent_effect() {
    let card = crate::compiler_activated_tests::compile_activation_fixture(
        "Green creatures can't attack unless their controller sacrifices a land of their choice for each green creature they control that's attacking.",
        "Enchantment",
    );
    let effects = &card.abilities[0].spec.effects;
    let [EffectSpec::StaticSelectedPermanentEffects { selector, effects }] = effects.as_slice()
    else {
        panic!("one static selected effect list");
    };
    assert_eq!(selector.permanent_types, [crate::PermanentType::Creature]);
    assert_eq!(selector.color, Some(crate::ManaColor::Green));
    assert_eq!(selector.object_relation, crate::StaticObjectRelation::Any);
    assert_eq!(
        effects,
        &[crate::StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesLand]
    );
}

#[test]
fn parses_subtype_grants_without_card_identity() {
    crate::compiler_aura::power::tests::power_limited_enchant_compiles_to_a_target_filter_and_renders();
    crate::compiler_static::attached_basic_land_type::tests::attached_island_type_compiles_and_renders_with_oracle_article();
    crate::compiler_triggers::attached_token_tests::assert_contracts();
    subtype_roundtrip::keyword_grants_preserve_plural_vocabulary_and_creature_qualifiers();
    crate::compiler_static::subtype_test_assertions::all_sliver_creatures_gain_trample();
    crate::compiler_static::subtype_test_assertions::all_slivers_gain_shroud();
    crate::compiler_static::subtype_test_assertions::compiles_frenzy_oracle_reminder_as_a_granted_trigger();
    crate::compiler_triggers::unblocked_pump_turn_test_assertions::unblocked_pump_retains_end_of_turn_duration();
    crate::compiler_static_sliver_tests::assert_all_sliver_creatures_compile_to_a_global_power_toughness_modifier();
    a_chosen_color_plurality_condition_compiles_into_a_buff_and_a_state_trigger();
    a_colored_attack_cost_compiles_into_a_typed_selected_permanent_effect();
    controller_creatures_menace_compiles_without_card_identity();
    crate::compiler_land_subtypes::tests::conditional_vigilance_on_a_gate_compiles_into_a_typed_static_effect();
    crate::compiler_static_other_controlled::tests::compiles_and_renders_other_controlled_modifier(
    );
    crate::compiler_static_other_creatures::tests::other_creatures_modifier_compiles_renders_and_excludes_its_source();
    crate::compiler_triggers_land_damage_tests::named_land_damage_source_keeps_its_card_name();
}

fn controller_creatures_menace_compiles_without_card_identity() {
    let card = crate::compiler_activated_tests::compile_activation_fixture(
        "Creatures you control have menace.",
        "Enchantment",
    );
    let effects = &card.abilities[0].spec.effects;
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
            if selector.controller == crate::StaticControllerScope::SourceController
                && effects == &[crate::StaticPermanentEffect::GrantKeyword(crate::GrantedKeyword::Menace)]
    ));
}

#[test]
fn subtype_grants_compile_intrinsic_and_granted_definitions() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"5446c92f-ff22-4e9b-a2f6-e64c8560c1e0","name":"Generic Zombie Lord","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Zombie","oracle_text":"Other Zombie creatures have swampwalk. (They can't be blocked as long as defending player controls a Swamp.)\nOther Zombies have \"{B}: Regenerate this permanent.\"","power":"2","toughness":"3"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("subtype grants");

    assert_eq!(compiled.abilities.len(), 3);
    assert!(matches!(
        compiled.abilities[0].spec.effects.as_slice(),
        [EffectSpec::StaticPowerToughness {
            power: 0,
            toughness: 0,
            keyword: Some(crate::GrantedKeyword::Swampwalk),
            selector: StaticPermanentSelector {
                subtypes,
                object_relation: crate::StaticObjectRelation::OtherThanSource,
                ..
            },
        }] if subtypes == &["Zombie"]
    ));
    assert_eq!(
        compiled
            .abilities
            .iter()
            .filter(|ability| ability.intrinsic)
            .count(),
        2
    );
    let granted = compiled
        .abilities
        .iter()
        .find(|ability| !ability.intrinsic)
        .expect("granted regeneration definition");
    assert!(matches!(
        granted.ast,
        AbilityAst::ActivatedEffects { ref effects, .. }
            if matches!(effects.as_slice(), [crate::EffectSpec::Regenerate {
                recipient: crate::EffectRecipient::Source,
                rider: None,
            }])
    ));
    let content_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("content ruleset");
    let catalog = crate::build_catalog(vec![compiled], &content_ruleset).expect("catalog");
    let card = &catalog.cards[0];
    assert_eq!(
        catalog
            .face(card.default_face)
            .expect("face")
            .abilities
            .len(),
        2
    );
    assert_eq!(catalog.abilities.len(), 3);

    let energy_flux = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-0000000001a0","name":"Any Ability Grant","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment","oracle_text":"All artifacts have \"At the beginning of your upkeep, sacrifice this artifact unless you pay {2}.\""}"#,
        &ruleset,
    )
    .expect("object-set triggered ability grant");
    assert_eq!(energy_flux.abilities.len(), 2);
    assert!(matches!(
        energy_flux.abilities[0].ast,
        AbilityAst::StaticGrantAbility {
            selector: StaticPermanentSelector {
                ref permanent_types,
                ..
            },
            ..
        } if permanent_types == &[crate::PermanentType::Artifact]
    ));
    let granted = &energy_flux.abilities[1];
    assert!(!granted.intrinsic);
    let trigger = granted.spec.trigger.as_ref().expect("granted trigger");
    assert_eq!(
        trigger
            .resolution_payment
            .as_ref()
            .expect("granted payment")
            .effect_on,
        crate::ResolutionPaymentOutcome::Declined
    );
    assert!(matches!(
        granted.spec.effects.as_slice(),
        [crate::EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice]
    ));

    let cases = [
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-0000000001b1","name":"Generic Caribou Range","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant land you control\nEnchanted land has \"{W}{W}, {T}: Create a 0/1 white Caribou creature token.\"\nSacrifice a Caribou token: You gain 1 life."}"#,
            "Caribou",
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-0000000001b2","name":"Generic Hot Springs","layout":"normal","mana_cost":"{1}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant land you control\nEnchanted land has \"{T}: Prevent the next 1 damage that would be dealt to any target this turn.\""}"#,
            "Hot Springs",
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-0000000001b3","name":"Generic Earthlore","layout":"normal","mana_cost":"{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant land you control\nTap enchanted land: Target blocking creature gets +1/+2 until end of turn. Activate only if enchanted land is untapped."}"#,
            "Earthlore",
        ),
    ];

    for (source, name) in cases {
        let compiled = crate::compile_oracle_fixture(source, &ruleset)
            .unwrap_or_else(|error| panic!("{name} should compile: {error:?}"));
        assert!(matches!(
            compiled.abilities[0].spec.targets.as_slice(),
            [crate::TargetSpec {
                predicate: crate::TargetSpecPredicate::SourceControllerPermanentTypes(types),
                ..
            }] if types == &[crate::PermanentType::Land]
        ));
        if name == "Earthlore" {
            assert!(compiled.abilities.iter().any(|ability| {
                ability.spec.additional_costs
                    == [crate::AdditionalCostSpec::Extension(
                        crate::AdditionalCostExtension::TapAttachedPermanent,
                    )]
            }));
            assert!(
                !compiled
                    .abilities
                    .iter()
                    .any(|ability| matches!(ability.ast, AbilityAst::StaticGrantAbility { .. }))
            );
        } else {
            assert!(
                compiled
                    .abilities
                    .iter()
                    .any(|ability| matches!(ability.ast, AbilityAst::StaticGrantAbility { .. }))
            );
        }
    }

    let caribou = crate::compile_oracle_fixture(cases[0].0, &ruleset).expect("Caribou Range");
    assert!(caribou.abilities.iter().any(|ability| matches!(
        ability.spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Extension(crate::AdditionalCostExtension::SacrificeTokenSubtype(subtype))] if subtype == "Caribou"
    )));
    assert!(caribou.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::LifeGain {
                amount: crate::NumberExpr::Constant(1),
                recipient: crate::EffectRecipient::AbilityController,
            }
        )]
    )));

    let hot_springs = crate::compile_oracle_fixture(cases[1].0, &ruleset).expect("Hot Springs");
    assert!(hot_springs.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::PreventDamage {
                amount: crate::DamagePreventionAmount::Next(crate::NumberExpr::Constant(1)),
                subject: crate::DamagePreventionSubject::Recipient(crate::EffectRecipient::Target),
                ..
            }
        )]
    )));

    let earthlore = crate::compile_oracle_fixture(cases[2].0, &ruleset).expect("Earthlore");
    assert!(earthlore.abilities.iter().any(|ability| {
        ability
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| !activation.taps_source)
            && ability.spec.additional_costs
                == [crate::AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::TapAttachedPermanent,
                )]
            && matches!(
                ability.spec.targets.as_slice(),
                [crate::TargetSpec {
                    predicate: crate::TargetSpecPredicate::BlockingCreature,
                    ..
                }]
            )
    }));
    assert_breath_of_dreams_compiles_green_cumulative_upkeep_grant();
}

fn assert_breath_of_dreams_compiles_green_cumulative_upkeep_grant() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"477f5011-aaeb-4a5f-8a65-5fb45cb06389","name":"Breath of Dreams","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Enchantment","oracle_text":"Cumulative upkeep {U} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nGreen creatures have \"Cumulative upkeep {1}.\"","keywords":["Cumulative upkeep"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("Breath of Dreams");
    let grant = compiled
        .abilities
        .iter()
        .find(|ability| !ability.intrinsic)
        .expect("green cumulative upkeep grant");
    assert_eq!(
        grant
            .spec
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.resolution_payment.as_ref())
            .map(|payment| &payment.effect_on),
        Some(&crate::ResolutionPaymentOutcome::Declined)
    );
    assert!(matches!(
        grant.spec.effects.as_slice(),
        [crate::EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice]
    ));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("Breath ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("Breath catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        rendered.plain_text(&catalog).expect("Breath rules text"),
        "Cumulative upkeep {U}\nGreen creatures have \"Cumulative upkeep {1}.\""
    );
}
