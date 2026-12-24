#[path = "compiler_static_subtype_roundtrip_tests.rs"]
mod subtype_roundtrip;

use crate::{ReminderPolicy, RulesTextRenderer};
use vizier_rules::{ActionKind, Operation, ProposalKind};

fn a_colored_attack_cost_compiles_into_a_typed_selected_permanent_effect() {
    let card = crate::compiler_activated_tests::compile_activation_fixture(
        "Green creatures can't attack unless their controller sacrifices a land of their choice for each green creature they control that's attacking.",
        "Enchantment",
    );
    let ability = &card.abilities[0];
    let selector = ability.static_selector.as_ref().expect("typed selector");
    assert_eq!(selector.permanent_types, [crate::PermanentType::Creature]);
    assert_eq!(selector.color, Some(crate::ManaColor::Green));
    assert_eq!(selector.object_relation, crate::StaticObjectRelation::Any);
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(crate::StaticOperation::CantAttackUnlessControllerSacrificesLand)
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
    let ability = &card.abilities[0];
    let selector = ability.static_selector.as_ref().expect("typed selector");
    assert_eq!(
        selector.controller,
        crate::StaticControllerScope::SourceController
    );
    assert!(ability.keywords.contains(&crate::GrantedKeyword::Menace));
}

#[test]
fn subtype_grants_compile_intrinsic_and_granted_definitions() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"5446c92f-ff22-4e9b-a2f6-e64c8560c1e0","name":"Generic Zombie Lord","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Zombie","oracle_text":"Other Zombie creatures have swampwalk. (They can't be blocked as long as defending player controls a Swamp.)\nOther Zombies have \"{B}: Regenerate this permanent.\"","power":"2","toughness":"3"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("subtype grants");

    assert_eq!(compiled.abilities.len(), 3);
    let ability = &compiled.abilities[0];
    assert!(ability.keywords.contains(&crate::GrantedKeyword::Swampwalk));
    let selector = ability.static_selector.as_ref().expect("Zombie selector");
    assert_eq!(selector.subtypes, ["Zombie"]);
    assert_eq!(
        selector.object_relation,
        crate::StaticObjectRelation::OtherThanSource
    );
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
    assert!(
        granted
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| activation.mana_cost.is_some())
    );
    assert!(granted.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::RegenerateObject,
            ..
        }
    )));
    assert!(compiled.abilities.iter().any(|ability| matches!(
        crate::decode_static_operation(&ability.program),
        Ok(crate::StaticOperation::GrantAbility { ordinal, .. }) if ordinal == granted.ordinal
    )));
    let content_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("content ruleset");
    for ability in &compiled.abilities {
        content_ruleset
            .verify(&ability.program)
            .expect("verified ability");
    }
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
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&energy_flux))
        .expect("energy flux ruleset");
    let catalog =
        crate::build_catalog(vec![energy_flux.clone()], &linked).expect("energy flux catalog");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid energy flux catalog");
    let face = catalog.face(catalog.cards[0].default_face).expect("face");
    let grant = catalog.ability(face.abilities[0]).expect("intrinsic grant");
    let selector = &grant.static_contributions[0].selector;
    assert_eq!(
        selector.permanent_types,
        [catalog
            .registries
            .card_types
            .id_for("Artifact")
            .expect("artifact type")]
    );
    assert_eq!(selector.controller, crate::StaticControllerScope::Any);
    assert_eq!(selector.object_relation, crate::StaticObjectRelation::Any);
    let granted = &energy_flux.abilities[1];
    assert!(!granted.intrinsic);
    assert_eq!(
        energy_flux.abilities[0].program,
        crate::compiler_static::static_grant_ability_program(granted.ordinal)
    );
    let trigger = granted.spec.trigger.as_ref().expect("granted trigger");
    assert_eq!(
        trigger
            .resolution_payment
            .as_ref()
            .expect("granted payment")
            .effect_on,
        crate::ResolutionPaymentOutcome::Declined
    );
    assert!(granted.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::SacrificeObject,
            ..
        }
    )));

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

    let cards: Vec<_> = cases.iter().map(|(source, name)| {
        let card = crate::compile_oracle_fixture(source, &ruleset)
            .unwrap_or_else(|error| panic!("{name} should compile: {error:?}"));
        assert!(matches!(card.abilities[0].spec.targets.as_slice(),
            [crate::TargetSpec { predicate: crate::TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: vizier_rules::ObjectPredicate::All(filters), inputs,
            }, .. }] if filters.len() == 2
                && filters.contains(&vizier_rules::ObjectPredicate::CardTypes(crate::PermanentType::Land.runtime_bit()))
                && filters.contains(&vizier_rules::ObjectPredicate::ControlledBy(0))
                && inputs == &[crate::TargetSpecPredicateInput::Controller]
        ));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        for ability in &card.abilities {
            linked.verify(&ability.program).expect("verified ability");
            for program in &ability.continuous_programs {
                linked.verify(program).expect("verified contribution");
            }
        }
        card
    }).collect();

    let caribou = &cards[0];
    let hot_springs = &cards[1];
    let earthlore = &cards[2];
    for card in [caribou, hot_springs] {
        assert!(card.abilities.iter().any(|ability| matches!(
            crate::decode_static_operation(&ability.program),
            Ok(crate::StaticOperation::GrantAbility { ordinal, .. })
                if card.abilities.iter().any(|granted| !granted.intrinsic && granted.ordinal == ordinal)
        )));
    }
    assert!(caribou.abilities.iter().any(|ability| matches!(
        ability.spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Extension(crate::AdditionalCostExtension::SacrificeTokenSubtype(subtype))] if subtype == "Caribou"
    )));
    assert!(caribou.abilities.iter().any(|ability| {
        ability
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 1, .. }))
            && ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ProposeEvent {
                        kind: ProposalKind::LifeChange,
                        ..
                    } | Operation::ProposeEventWithResult {
                        kind: ProposalKind::LifeChange,
                        ..
                    }
                )
            })
    }));
    assert!(hot_springs.abilities.iter().any(|ability| {
        !ability.intrinsic
            && ability
                .program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ConstInt { value: 1, .. }))
            && ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::CreatePreventionShield,
                        ..
                    }
                )
            })
    }));
    assert!(earthlore.abilities.iter().any(|ability| {
        ability.spec.activation.as_ref().is_some_and(|activation| !activation.taps_source)
            && ability.spec.additional_costs == [crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::TapAttachedPermanent,
            )]
            && matches!(ability.spec.targets.as_slice(),
                [crate::TargetSpec { predicate: crate::TargetSpecPredicate::ObjectMatching {
                    domain: vizier_content_magic::TargetObjectDomain::Permanent,
                    predicate: vizier_rules::ObjectPredicate::All(filters), .. }, .. }]
                    if filters.contains(&vizier_rules::ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()))
                        && filters.contains(&vizier_rules::ObjectPredicate::Blocking)
            )
    }));
    assert!(!earthlore.abilities.iter().any(|ability| matches!(
        crate::decode_static_operation(&ability.program),
        Ok(crate::StaticOperation::GrantAbility { .. })
    )));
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
    assert!(grant.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::SacrificeObject,
            ..
        }
    )));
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
