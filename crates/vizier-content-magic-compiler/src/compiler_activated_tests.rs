use crate::AdditionalCostExtension;
use crate::compiler_drk_capability_tests::Step;
use vizier_rules::{IntegerComparison, Operation, QueryKind, ScheduleBoundaryKind};

use crate::{
    ActivationCondition, ActivationConditionValue, ActivationTiming, ActivationTracking,
    AdditionalCostSpec, EffectDuration, GrantedKeyword, PermanentType, TargetSpec,
    TargetSpecPredicate, TriggerStep, compile_json_line, default_ruleset,
};

#[test]
fn activated_tap_and_untap_select_the_enchanted_creature_without_targeting() {
    let source = include_str!("../../../fixtures/cards/sets/SOK/candidates.jsonl")
        .lines()
        .find(|line| line.contains("03d32ace-dd99-48c6-bcae-9b915d041aef"))
        .expect("Freed from the Real fixture");
    let compiled = crate::compile_oracle_fixture(source, &default_ruleset().unwrap())
        .expect("Freed from the Real");
    let activations = compiled
        .abilities
        .iter()
        .filter(|ability| ability.spec.kind == crate::AbilityKind::Activated)
        .collect::<Vec<_>>();
    assert_eq!(activations.len(), 2);
    for (ability, tapped) in activations.into_iter().zip([true, false]) {
        assert!(ability.spec.targets.is_empty());
        assert_eq!(
            ability.spec.activation.as_ref().unwrap().timing,
            ActivationTiming::Any
        );
        default_ruleset().unwrap().verify(&ability.program).unwrap();
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::Query {
                kind: QueryKind::AttachedObject,
                ..
            }
        )));
        assert_eq!(
            crate::compiler_drk_capability_tests::steps(ability),
            [
                Step::Bool(tapped),
                Step::Event(vizier_rules::ProposalKind::TapState)
            ]
        );
    }
}

#[test]
fn optional_target_tap_state_choice_composes_with_activation_costs() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000255","name":"Generic Elder Druid","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Elf Druid","oracle_text":"{3}{G}, {T}: You may tap or untap target artifact, creature, or land.","power":"2","toughness":"2"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset)
        .expect("targeted tap-state choice activation");
    let ability = &compiled.abilities[0].spec;
    assert!(ability.activation.as_ref().is_some_and(|activation| {
        activation.taps_source
            && activation.mana_cost.as_ref().is_some_and(|cost| {
                cost.symbols
                    == [
                        crate::ManaSymbol::Generic(3),
                        crate::ManaSymbol::Kind(crate::ManaKind::Green),
                    ]
            })
    }));
    let action = &compiled.abilities[0];
    assert!(crate::catalog_builder::display::is_node_lowered(action));
    assert!(
        matches!(
            action.program.operations.as_slice(),
            [
                Operation::ValidateTarget { target, .. },
                Operation::ApplyAction { kind: vizier_rules::ActionKind::ChooseTappedState, inputs, item_bound: 1, .. },
                Operation::Return,
            ] if inputs == &[*target]
        ),
        "{:?}",
        action.program
    );
    assert!(matches!(
        ability.targets.as_slice(),
        [TargetSpec {
            predicate: TargetSpecPredicate::PermanentTypes(types),
            ..
        }] if types == &[
            PermanentType::Artifact,
            PermanentType::Creature,
            PermanentType::Land,
        ]
    ));
}
#[test]
fn activation_step_windows_compose_with_effects_costs_and_tracking() {
    crate::compiler_activated::forecast::tests::forecast_composes_effects_and_round_trips();
    crate::compiler_activated::forecast::tests::forecast_rejects_missing_reveal_and_extra_limits();
    crate::compiler_meld::tests::printed_fronts_link_without_creating_a_meld_creature_keyword();
    crate::compiler_meld::tests::malformed_layout_and_marker_on_an_ordinary_card_are_refused();
    crate::compiler_meld::tests::catalog_round_trip_rebuilds_the_same_typed_pair();
    crate::compiler_activated::transform::tests::assertions();
    crate::compiler_ice_capability_tests::all_assertions();
    cost_assertions::activation_step_windows_compose_with_effects_costs_and_tracking();
}
#[test]
fn sacrifice_costs_compose_with_typed_activation_effects_and_limits() {
    crate::compiler_activated_team_keyword_tests::sacrifice_source_grants_flying_to_controlled_creatures();
    let ruleset = default_ruleset().expect("ruleset");
    let sources = [
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000241","name":"Generic Upkeep Gate","layout":"normal","mana_cost":"{B}{B}","type_line":"Enchantment","oracle_text":"Sacrifice a creature: Destroy target artifact. Activate only during your upkeep and only once each turn."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000242","name":"Generic Artifact Lobber","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Orc","oracle_text":"{T}, Sacrifice an artifact: This creature deals 2 damage to any target.","power":"1","toughness":"1"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000243","name":"Generic Artifact Priest","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Human Cleric","oracle_text":"{T}, Sacrifice an artifact: Add an amount of {B} equal to the sacrificed artifact's mana value.","power":"1","toughness":"2","produced_mana":["B"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000244","name":"Generic Artifact Sage","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Human Artificer","oracle_text":"{T}, Sacrifice an artifact: Draw a card.","power":"1","toughness":"2"}"#,
    ];
    let compiled = sources.map(|source| {
        crate::compile_oracle_fixture(source, &ruleset).expect("composed sacrifice activation")
    });

    assert!(compiled.iter().all(|card| matches!(
        card.abilities[0].spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Sacrifice(_)]
    )));
    let gate = &compiled[0].abilities[0].spec;
    assert!(gate.activation.as_ref().is_some_and(|activation| {
        activation.timing == ActivationTiming::during_step(crate::TriggerStep::Upkeep, true)
            && activation.tracking == ActivationTracking::OnceEachTurn
    }));
    // Node lowering: the sacrifice is a cost, and the program destroys the
    // target with regeneration allowed or deals the damage to it.
    assert!(compiled[0].abilities[0].display.is_some());
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&compiled[0].abilities[0]),
        [
            Step::Bool(true),
            Step::Action(vizier_rules::ActionKind::DestroyObject),
        ]
    );
    assert!(compiled[1].abilities[0].display.is_some());
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&compiled[1].abilities[0]),
        [
            Step::Int(2),
            Step::Event(vizier_rules::ProposalKind::Damage)
        ]
    );
    assert!(
        compiled[2].abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::Query {
                    kind: vizier_rules::QueryKind::ObjectManaValue,
                    ..
                }
            ))
    );
    assert!(
        compiled[2].abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::AddResource,
                    ..
                }
            ))
    );
    assert!(
        compiled[2].abilities[0]
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| activation.mana_ability)
    );
    assert!(compiled[3].abilities[0].display.is_some());
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&compiled[3].abilities[0]),
        [Step::Int(1), Step::Event(vizier_rules::ProposalKind::Draw)]
    );
}

#[test]
fn source_counter_costs_compose_with_typed_activation_effects() {
    crate::compiler_activated::counter_targets::tests::numeric_source_counter_cost_round_trips_and_renders();
    crate::compiler_activated::counter_targets::tests::numeric_source_counter_cost_refuses_other_sources_and_target_shapes();
    crate::compiler_ice_tests::ice_chromatic_armor_reaches_typed_counter_and_color_compiler();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000252","name":"Generic Counter Construct","layout":"normal","mana_cost":"{6}","type_line":"Artifact Creature — Construct","oracle_text":"This creature enters with three +1/+1 counters on it.\nRemove a +1/+1 counter from this creature: It deals 1 damage to any target.","power":"1","toughness":"1","keywords":[]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("source-counter damage activation");

    assert!(matches!(
        compiled.abilities[1].spec.activation.as_ref(),
        Some(activation) if activation.source_counter_cost == Some(crate::SourceCounterCostSpec {
            counter: crate::CounterKind::PlusOnePlusOne,
            count: 1,
        })
    ));
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&compiled.abilities[1]),
        [
            Step::Int(1),
            Step::Event(vizier_rules::ProposalKind::Damage)
        ]
    );
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Damage,
                    ..
                }
            ))
    );

    for effect in ["Draw a card.", "Regenerate this creature.", "Add {C}."] {
        let clause = format!("{{1}}, Remove two +1/+1 counters from this creature: {effect}");
        let fixture = compile_activation_fixture(&clause, "Creature");
        let activation = fixture.abilities[0]
            .spec
            .activation
            .as_ref()
            .expect("composed cost");
        assert_eq!(
            activation.source_counter_cost,
            Some(crate::SourceCounterCostSpec {
                counter: crate::CounterKind::PlusOnePlusOne,
                count: 2,
            })
        );
        assert_eq!(
            activation.mana_cost.as_ref().expect("mana cost").symbols,
            [crate::ManaSymbol::Generic(1)]
        );
    }
    crate::compiler_source_counter_activation_tests::assert_counter_abilities_compile_to_typed_entry_change_and_mana_programs();
    crate::compiler_source_counter_activation_tests::assert_delayed_spell_cast_counter_activation_uses_typed_links();
    crate::compiler_source_counter_activation_tests::assert_self_first_strike_activation_compiles_to_temporary_characteristics();
    crate::compiler_source_counter_activation_tests::assert_spore_counter_creature_compiles_token_and_saproling_costs();
    crate::compiler_fem_tests::assert_fem_card_routes();
}

#[test]
fn numeric_activation_condition_composes_with_an_existing_draw_effect() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000240","name":"Generic Archive","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {C}.\n{T}: Draw a card. Activate only if you have exactly seven cards in hand.","produced_mana":["C"]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("conditional draw activation");
    // Node lowering: the draw ability's program draws one card.
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability.display.is_some()
                && crate::compiler_drk_capability_tests::steps(ability)
                    == [Step::Int(1), Step::Event(vizier_rules::ProposalKind::Draw)]
        })
        .expect("draw ability");
    assert_eq!(
        ability
            .spec
            .activation
            .as_ref()
            .expect("activation")
            .conditions,
        [ActivationCondition {
            value: ActivationConditionValue::ActivatorHandSize,
            comparison: IntegerComparison::Equal,
            operand: 7,
        }]
    );
    assert!(
        crate::compile_oracle_fixture(
            &source.replace("exactly seven cards", "about seven cards"),
            &ruleset,
        )
        .is_err()
    );
    let clause = "{B}: Return this card from your graveyard to the battlefield. Activate only during your upkeep and only if three or more creature cards are above this card.";
    let card = compile_activation_fixture(clause, "Creature — Zombie");
    let activation = card.abilities[0]
        .spec
        .activation
        .as_ref()
        .expect("activation");
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::ZoneMove,
                    ..
                }
            ))
    );
    assert_eq!(
        activation.active_zones,
        Some(vec![crate::AbilityZone::Graveyard])
    );
    assert_eq!(
        activation.timing,
        ActivationTiming::during_step(TriggerStep::Upkeep, true)
    );
    assert_eq!(
        activation.conditions,
        [ActivationCondition {
            value: ActivationConditionValue::CreatureCardsAboveSource,
            comparison: IntegerComparison::GreaterThanOrEqual,
            operand: 3,
        }]
    );
}

#[test]
fn additional_sacrifice_life_gain_uses_the_objects_toughness() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000185","name":"Generic Sacrifice Sanctuary","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}, Sacrifice a creature: You gain life equal to the sacrificed creature's toughness."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("sacrificed-toughness life gain");
    let ability = &compiled.abilities[0];

    assert!(matches!(
        ability.spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Sacrifice(TargetSpecPredicate::PermanentTypes(types))]
            if types == &[PermanentType::Creature]
    ));
    assert!(crate::catalog_builder::display::is_node_lowered(ability));
    let [controller, paid] = ability.program.parameters.as_slice() else {
        panic!("{:?}", ability.program);
    };
    assert_eq!(paid.value_type, vizier_rules::ValueType::Object);
    assert!(
        matches!(
            ability.program.operations.as_slice(),
            [
                Operation::Query { kind: QueryKind::ObjectToughness, inputs, out: toughness },
                Operation::ConstInt { value: 0, out: zero },
                Operation::CheckedSubtractFloorZero { left, right, out: amount },
                Operation::ProposeEvent { kind: vizier_rules::ProposalKind::LifeChange, inputs: life },
                Operation::Return,
            ] if inputs == &[*paid] && left == toughness && right == zero && life == &[*controller, *amount]
        ),
        "{:?}",
        ability.program
    );
    crate::compiler_ice_tests::freyalise_supplicant_compiler_assertions();
    crate::compiler_ice_tests::gangrenous_zombies_compiler_assertions();
    crate::compiler_ice_tests::sunstone_compiler_assertions();
}

#[test]
fn source_untap_activation_accepts_typed_upkeep_timing() {
    let compiled = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000179","name":"Generic Sleeping Giant","layout":"normal","mana_cost":"{9}","type_line":"Artifact Creature — Golem","oracle_text":"{9}: Untap this creature. Activate only during your upkeep.","power":"9","toughness":"9"}"#,
        &default_ruleset().expect("ruleset"),
    )
    .expect("timed source untap");

    // Node lowering: the untap is a tap-state event the program proposes.
    assert!(compiled.abilities[0].display.is_some());
    let activation = compiled.abilities[0].spec.activation.as_ref().unwrap();
    assert_eq!(
        activation.timing,
        ActivationTiming::during_step(crate::TriggerStep::Upkeep, true)
    );
    assert_eq!(
        activation.mana_cost.as_ref().unwrap().symbols,
        [crate::ManaSymbol::Generic(9)]
    );
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&compiled.abilities[0]),
        [
            Step::Bool(false),
            Step::Event(vizier_rules::ProposalKind::TapState)
        ]
    );
    crate::compiler_activation_flying_tests::assert_controlled_flying_creature_condition_is_typed();
}
#[test]
fn target_pumps_compose_signed_values_and_duration() {
    use crate::compiler_activated::object_set_pump::tests as team;
    crate::compiler_activated::creature_count_pump::tests::controller_creature_count_pump_compiles(
    );
    crate::compiler_activated::attached_land_animation::tests::genju_animation_is_typed_as_an_attached_black_spirit_with_a_granted_pump();
    crate::compiler_activated::attached_return::tests::phantom_wings_compiles_its_sacrifice_return_ability();
    cost_assertions::nature_s_kiss_cost_exiles_only_the_graveyards_top_card();
    crate::compiler_triggers::attached_land_graveyard::tests::genju_return_triggers_for_an_enchanted_swamp_and_is_optional();
    team::controlled_team_boost_preserves_typed_effect_and_round_trips();
    let compiled = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000181","name":"Generic Creature Tuner","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{T}: Target creature gets +1/+1 until end of turn.\n{3}, {T}: Target creature gets -2/-0 until end of turn."}"#,
        &default_ruleset().expect("ruleset"),
    )
    .expect("generic signed target pumps");
    crate::compiler_activated_capability_tests::assert_subtype_target_pump();
    assert_eq!(compiled.abilities.len(), 2);
    // Node lowering: each target's signed change until end of turn.
    for (ability, (power, toughness)) in compiled.abilities.iter().zip([(1, 1), (-2, 0)]) {
        assert_eq!(
            ability.spec.targets[0].predicate,
            crate::TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        );
        assert_eq!(
            crate::compiler_drk_capability_tests::steps(ability),
            [
                Step::Int(power),
                Step::Int(toughness),
                Step::Action(vizier_rules::ActionKind::CreateContinuousEffect),
            ]
        );
    }
}

#[test]
fn random_discard_target_pump_compiles_without_card_identity() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000184","name":"Generic Coral Device","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{1}, Discard a card at random: Target creature gets +2/+2 until end of turn."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("random-discard target pump");

    // Node lowering: the random discard is the cost, and the pump a
    // continuous effect of the program.
    assert!(compiled.abilities[0].display.is_some());
    assert!(matches!(
        compiled.abilities[0].spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Extension(
            AdditionalCostExtension::DiscardRandomCards(1)
        )]
    ));
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&compiled.abilities[0]),
        [
            Step::Int(2),
            Step::Int(2),
            Step::Action(vizier_rules::ActionKind::CreateContinuousEffect),
        ]
    );
    assert!(
        crate::compile_oracle_fixture(&source.replace("at random", "chosen at random"), &ruleset)
            .is_err()
    );
    chosen_land_discard_damage_compiles_with_lki_query_and_any_player_authority();
    ice_owned_destroy_colored_discard_and_delayed_exile_compile_typed();
}

fn ice_owned_destroy_colored_discard_and_delayed_exile_compile_typed() {
    let ruleset = default_ruleset().expect("ruleset");
    let owned = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000328","name":"Generic Despotic Device","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{T}: Destroy target permanent you own. It can't be regenerated."}"#,
        &ruleset,
    )
    .expect("owned nonregenerable destroy");
    // Node lowering: a permanent its controller owns, destroyed without
    // regeneration.
    assert_eq!(
        owned.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::OwnedBy(0),
            inputs: vec![crate::TargetSpecPredicateInput::Controller],
        }
    );
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&owned.abilities[0]),
        [
            Step::Bool(false),
            Step::Action(vizier_rules::ActionKind::DestroyObject)
        ]
    );

    let sorcerer = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000330","name":"Generic Sorcerer","layout":"normal","mana_cost":"{2}{U}","type_line":"Creature — Human Wizard","oracle_text":"{T}, Discard a nonblack card: Draw a card.\n{T}, Discard a black card: Draw two cards, then discard one of them.","power":"1","toughness":"1"}"#,
        &ruleset,
    )
    .expect("colored discard costs");
    assert!(matches!(
        sorcerer.abilities.as_slice(),
        [first, second]
            if matches!(first.spec.additional_costs.as_slice(), [AdditionalCostSpec::Extension(AdditionalCostExtension::DiscardCard { color: crate::ManaColor::Black, nonmatching: true })])
                && matches!(second.spec.additional_costs.as_slice(), [AdditionalCostSpec::Extension(AdditionalCostExtension::DiscardCard { color: crate::ManaColor::Black, nonmatching: false })])

    ));

    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&sorcerer.abilities[0]),
        [Step::Int(1), Step::Event(vizier_rules::ProposalKind::Draw)]
    );
    assert!(
        sorcerer.abilities[1]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::DrawThenDiscardChosen,
                    ..
                }
            ))
    );
    assert!(
        sorcerer.abilities[1]
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 2, .. }))
    );
    assert!(
        sorcerer.abilities[1]
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 1, .. }))
    );
    assert!(
        sorcerer.abilities[1]
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstBool { value: true, .. }))
    );
    for ability in &sorcerer.abilities {
        ruleset.verify(&ability.program).unwrap();
    }

    let necro = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000331","name":"Generic Necropotence","layout":"normal","mana_cost":"{B}{B}{B}","type_line":"Enchantment","oracle_text":"Pay 1 life: Exile the top card of your library face down. Put that card into your hand at the beginning of your next end step."}"#,
        &ruleset,
    )
    .expect("life-paid delayed exile");
    assert_eq!(
        necro.abilities[1].program,
        vizier_content_magic::scheduled_exile_return::program()
    );
    assert!(necro.abilities[0].program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ForEach { operations, .. }
            if operations.iter().any(|operation| matches!(
                operation,
                Operation::ApplyAction { kind: vizier_rules::ActionKind::MoveAttachedObject, .. }
            ))
    )));
}

include!("compiler_activated_discard_tests.rs");

#[test]
fn tapped_interval_target_pump_compiles_without_card_identity() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000186","name":"Generic Battle Device","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"You may choose not to untap this artifact during your untap step.\n{2}, {T}: Target creature gets +2/-2 for as long as this artifact remains tapped."}"#;
    let ruleset = default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("tapped-interval pump");
    assert_eq!(card.abilities.len(), 2);
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&card.abilities[1]),
        [
            Step::Int(2),
            Step::Int(-2),
            Step::Action(vizier_rules::ActionKind::CreateContinuousEffect),
        ]
    );
    assert!(
        card.abilities[1]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ConstDuration {
                    value: vizier_rules::DurationKind::WhileSourceRemainsTapped,
                    ..
                }
            ))
    );
}

#[test]
fn hand_inspection_compiles_without_card_identity() {
    crate::compiler_hand_inspection::tests::hand_inspection_compilation_contract();
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000163","name":"Generic Hand Inspector","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}: Look at target player's hand."}"#,
            &ruleset,
        )
        .expect("hand inspection");
    let inspection = &compiled.abilities[0];
    assert!(
        inspection
            .spec
            .activation
            .as_ref()
            .is_some_and(|cost| cost.taps_source)
    );
    assert_eq!(
        inspection.spec.targets[0].predicate,
        TargetSpecPredicate::Player
    );
    let [subject, viewer] = inspection.program.parameters.as_slice() else {
        panic!("target player and controller parameters")
    };
    assert!(matches!(inspection.program.operations.as_slice(), [
        Operation::ValidateTarget {target, target_spec: 1},
        Operation::ConstBool {out: random, value: false},
        Operation::ApplyAction {
            kind: vizier_rules::ActionKind::InspectHand, inputs,
            continuation_slot: None, item_bound: 1,
        },
        Operation::Return,
    ] if target == subject && inputs.as_slice() == [*viewer, *subject, *random]));

    let mill = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000164","name":"Generic Mill","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{2}, {T}: Target player mills two cards.","keywords":["Mill"]}"#,
            &ruleset,
        )
        .expect("target-player mill");
    assert_eq!(
        mill.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::Player
    );
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&mill.abilities[0]),
        [
            Step::Int(2),
            Step::Event(vizier_rules::ProposalKind::ZoneMove)
        ]
    );
    assert!(
        mill.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::Select {
                        selector: vizier_rules::SelectorKind::TopObjectsInRegion,
                        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                        ..
                    }
                )
            })
    );
    assert!(
        mill.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::Simultaneous {
                        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                        ..
                    }
                )
            })
    );
    assert!(crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000165","name":"Near Mill","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{2}, {T}: Target player discards the top two cards of their library."}"#,
            &ruleset,
        )
        .is_err());
}

#[test]
fn artifact_sacrifice_costs_preserve_effect_and_timing() {
    let ruleset = default_ruleset().expect("ruleset");
    let sacrifice_pump = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000172","name":"Generic Artifact Eater","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Atog","oracle_text":"Sacrifice an artifact: This creature gets +2/+2 until end of turn.","power":"1","toughness":"2"}"#,
            &ruleset,
        )
        .expect("additional-sacrifice pump");
    assert!(matches!(
        sacrifice_pump.abilities[0].spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Sacrifice(
            crate::TargetSpecPredicate::PermanentTypes(types)
        )] if types == &[PermanentType::Artifact]
    ));
    assert!(sacrifice_pump.abilities[0].display.is_some());
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&sacrifice_pump.abilities[0]),
        [
            Step::Int(2),
            Step::Int(2),
            Step::Action(vizier_rules::ActionKind::CreateContinuousEffect),
        ]
    );

    let upkeep_counter = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000173","name":"Generic Artifact Smith","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Dwarf Artificer","oracle_text":"{T}, Sacrifice an artifact: Put a +1/+1 counter on target creature. Activate only during your upkeep.","power":"1","toughness":"1"}"#,
            &ruleset,
        )
        .expect("additional-sacrifice target counter");
    assert!(
        upkeep_counter.abilities[0]
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| activation.taps_source
                && activation.timing
                    == crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, true))
    );
    assert!(upkeep_counter.abilities[0].display.is_some());
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&upkeep_counter.abilities[0]),
        [
            Step::Int(1),
            Step::Int(1),
            Step::Event(vizier_rules::ProposalKind::CounterChange)
        ]
    );
    assert!(
        upkeep_counter.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::CounterChange,
                    ..
                }
            ))
    );
    cost_assertions::any_upkeep_counter_compiles_without_card_identity();

    let ring = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000174","name":"Any Draw Ring","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"{2}, {T}, Discard the last card you drew this turn: Draw a card."}"#,
            &ruleset,
        )
        .expect("last-drawn-card activation cost");
    assert!(matches!(
        ring.abilities[0].spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Extension(
            AdditionalCostExtension::DiscardLastCardDrawnThisTurn
        )]
    ));
    assert!(ring.abilities[0].display.is_some());
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&ring.abilities[0]),
        [Step::Int(1), Step::Event(vizier_rules::ProposalKind::Draw)]
    );
}
#[test]
fn targeted_damage_can_schedule_source_destruction() {
    crate::compiler_fixed_opponent_damage_tests::assert_activated_fixed_damage_targets_opponent_and_renders();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000184","name":"Any Launcher","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}: This artifact deals 1 damage to any target. Destroy this artifact at the beginning of the next end step. Activate only if you've controlled this artifact continuously since the beginning of your most recent turn."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("scheduled source destruction");
    let [primary, linked] = compiled.abilities.as_slice() else {
        panic!("primary and linked scheduled ability")
    };
    assert!(primary.spec.activation.as_ref().is_some_and(|activation| {
        activation.timing == crate::ActivationTiming::ContinuouslyControlledSinceTurnStart
    }));
    assert!(primary.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Damage,
            ..
        }
    )));
    assert!(primary.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ConstScheduleBoundary { value, .. }
            if *value == ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End)
    )));
    assert!(primary.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: vizier_rules::ActionKind::ScheduleProgram,
            ..
        }
    )));
    assert!(linked.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: vizier_rules::ActionKind::DestroyObject,
            ..
        }
    )));
}

#[test]
fn opponent_chosen_target_group_compiles_without_card_identity_dispatch() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000313","name":"Any Witches","layout":"normal","mana_cost":"{B}{B}","type_line":"Creature — Human Wizard","oracle_text":"{T}: This creature deals 1 damage to any target and 1 damage to any target of an opponent's choice.","power":"1","toughness":"3","colors":["B"]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("opponent-chosen target group");
    let ability = &compiled.abilities[0];
    assert!(matches!(
        ability.spec.targets.as_slice(),
        [first, second]
            if first.chooser == crate::TargetChooser::AbilityController
                && second.chooser
                    == crate::TargetChooser::OpponentChosenByAbilityController
                && first.predicate == TargetSpecPredicate::Any
                && second.predicate == TargetSpecPredicate::Any
    ));
    assert_eq!(
        ability
            .program
            .operations
            .iter()
            .filter(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Damage,
                    ..
                }
            ))
            .count(),
        2
    );
    let unequal = source.replace(
        "and 1 damage to any target of an opponent's choice",
        "and 2 damage to any target of an opponent's choice",
    );
    assert!(crate::compile_oracle_fixture(&unequal, &ruleset).is_ok());
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000401","name":"Any Text Shaman","layout":"normal","mana_cost":"{U}","type_line":"Creature — Human Wizard","oracle_text":"{T}: Change the text of target white enchantment you control that doesn't have cumulative upkeep by replacing all instances of one color word with another. That enchantment gains \"Cumulative upkeep {1}.\"","power":"1","toughness":"1"}"#;
    let compiled = crate::compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
        .expect("text-changing ability");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| ability.ordinal == 0)
        .expect("activated text-changing ability");
    assert!(matches!(
        ability.spec.targets.as_slice(),
        [TargetSpec {
            predicate: TargetSpecPredicate::WhiteEnchantmentWithoutCumulativeUpkeep,
            ..
        }]
    ));
    assert!(ability.display.is_some());
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: vizier_rules::ActionKind::ChooseTextWordSubstitution,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::ConstInt { value, .. } if *value == crate::TextWordDomain::Color as i64)));
    ruleset.verify(&ability.program).unwrap();
    let Ok(crate::StaticOperation::GrantAbility {
        independent: false,
        ordinal: granted_ability_ordinal,
        only_if_no_rampage: false,
    }) = crate::decode_static_operation(&ability.continuous_programs[0])
    else {
        panic!("target receives the linked ability");
    };
    let granted = compiled
        .abilities
        .iter()
        .find(|candidate| candidate.ordinal == granted_ability_ordinal)
        .expect("hidden granted cumulative-upkeep ability");
    assert!(!granted.intrinsic);
    let trigger = granted
        .spec
        .trigger
        .as_ref()
        .expect("granted cumulative-upkeep trigger");
    assert!(matches!(
        trigger
            .resolution_payment
            .as_ref()
            .map(|payment| &payment.cost),
        Some(crate::ResolutionPaymentCostSpec::PerSourceCounter {
            counter: crate::CounterKind::Age,
            ..
        })
    ));

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000401","name":"Any Text Shaman","layout":"normal","mana_cost":"{U}","type_line":"Creature — Human Wizard","oracle_text":"{T}: Change the text of target white enchantment you control that doesn't have cumulative upkeep by replacing all instances of one color word with another. (For example, you may change \"black creatures can't attack\" to \"blue creatures can't attack.\") That enchantment gains \"Cumulative upkeep {1}.\" (At the beginning of its controller's upkeep, that player puts an age counter on it, then sacrifices it unless they pay its upkeep cost for each age counter on it.)","power":"1","toughness":"1"}"#;
    let ruleset = default_ruleset().expect("ruleset");
    let node =
        crate::compile_oracle_fixture(source, &ruleset).expect("ability with Oracle reminder text");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    // The display template omits both reminders and preserves the
    // instruction following the first one.
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        r#"{T}: Change the text of target white enchantment you control that doesn't have cumulative upkeep by replacing all instances of one color word with another. That enchantment gains "Cumulative upkeep {1}.""#
    );
}

#[test]
fn target_base_power_toughness_uses_a_generic_continuous_effect() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000185","name":"Any Base Setter","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Human Wizard","oracle_text":"{T}: Target creature other than this creature has base power and toughness 0/2 until end of turn.","power":"1","toughness":"1"}"#;
    let node = crate::compile_oracle_fixture(source, &ruleset).expect("base power and toughness");
    assert_eq!(
        node.abilities[0].spec.targets[0].predicate,
        crate::oracle_node::bindings_tests::another_creature()
    );
    let [ability] = node.abilities.as_slice() else {
        panic!("one base-setting ability")
    };
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(ability),
        [
            Step::Int(0),
            Step::Int(2),
            Step::Action(vizier_rules::ActionKind::CreateContinuousEffect),
        ]
    );
    assert!(matches!(
        ability
            .continuous_programs
            .iter()
            .map(crate::decode_static_operation)
            .collect::<Vec<_>>()
            .as_slice(),
        [Ok(crate::StaticOperation::SetCapturedBasePowerToughness {
            target_capture: 0,
            power_capture: 1,
            toughness_capture: Some(2),
        })]
    ));
    let inclusive =
        crate::compile_oracle_fixture(&source.replace("other than this creature ", ""), &ruleset)
            .expect("inclusive creature target");
    assert!(matches!(
        inclusive.abilities[0].spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: crate::TargetSpecPredicate::PermanentTypes(types),
            ..
        }] if types == &[PermanentType::Creature]
    ));
}

#[test]
fn target_base_power_only_preserves_toughness_and_target_qualifiers() {
    use vizier_rules::{ObjectPredicate, Operation};
    let ruleset = default_ruleset().expect("ruleset");
    let flying = r#"{"oracle_id":"00000000-0000-4000-8000-00000000018a","name":"Any Wing Binder","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Target creature with flying has base power 0 until end of turn."}"#;
    let attacking = r#"{"oracle_id":"00000000-0000-4000-8000-00000000018b","name":"Any War Singer","layout":"normal","mana_cost":"{4}","type_line":"Creature — Plant","oracle_text":"{T}: Target attacking creature has base power 0 until end of turn.","power":"0","toughness":"3"}"#;

    for (source, qualifier) in [
        (
            flying,
            ObjectPredicate::Keyword(GrantedKeyword::Flying.runtime_tag()),
        ),
        (attacking, ObjectPredicate::Attacking),
    ] {
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("base-power-only ability");
        let [ability] = compiled.abilities.as_slice() else {
            panic!("one base-power ability")
        };
        let [target] = ability.spec.targets.as_slice() else {
            panic!("one target")
        };
        assert_eq!(
            target.predicate,
            crate::TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: ObjectPredicate::All(vec![
                    ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()),
                    qualifier,
                ]),
                inputs: Vec::new(),
            }
        );
        assert!(matches!(ability.program.operations.as_slice(), [
            Operation::ValidateTarget {target, ..},
            Operation::ConstInt {out: zero, value: 0},
            Operation::Capture {capture_tag: 0, value: subject},
            Operation::Capture {capture_tag: 1, value: power},
            ..
        ] if target == subject && power == zero));
        assert!(matches!(
            ability
                .continuous_programs
                .iter()
                .map(crate::decode_static_operation)
                .collect::<Vec<_>>()
                .as_slice(),
            [Ok(crate::StaticOperation::SetCapturedBasePowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: None,
            })]
        ));
    }
}

#[test]
fn attacking_creature_can_be_untapped_and_isolated_from_combat_damage() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000186","name":"Any Combat Horse","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{2}, {T}: Untap target attacking creature you control. Prevent all combat damage that would be dealt to and dealt by that creature this turn."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("combat damage isolation");
    let [ability] = compiled.abilities.as_slice() else {
        panic!("one combat prevention ability")
    };
    assert_eq!(
        ability.spec.targets[0].predicate,
        TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::All(vec![
                vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                vizier_rules::ObjectPredicate::ControlledBy(0),
                vizier_rules::ObjectPredicate::Attacking,
            ]),
            inputs: vec![crate::TargetSpecPredicateInput::Controller],
        }
    );
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::TapState,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: vizier_rules::ActionKind::CreateObjectCombatDamagePrevention,
            ..
        }
    )));
    let generic = crate::compile_oracle_fixture(
        &source.replace("attacking creature you control", "attacking creature"),
        &ruleset,
    )
    .expect("combat damage isolation may target any attacking creature");
    assert_eq!(
        generic.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::All(vec![
                vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                vizier_rules::ObjectPredicate::Attacking,
            ]),
            inputs: Vec::new(),
        }
    );
}

#[test]
fn activated_composition_reuses_cost_target_and_zone_primitives() {
    let ruleset = default_ruleset().expect("ruleset");
    let cards = [
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000301","name":"Generic Archaeologist","layout":"normal","mana_cost":"{1}{W}{W}","type_line":"Creature — Human Artificer","oracle_text":"{W}{W}, {T}: Return target artifact card from your graveyard to your hand.","power":"1","toughness":"1"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000302","name":"Generic Altar","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"Sacrifice a creature: Add {C}{C}.","produced_mana":["C"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000303","name":"Generic Graveyard","layout":"normal","type_line":"Land","oracle_text":"{T}: Regenerate target Elephant."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000304","name":"Generic Sultan","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Human Noble","oracle_text":"{T}: Destroy target Djinn or Efreet.","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000305","name":"Generic Mine","layout":"normal","type_line":"Land","oracle_text":"{T}, Sacrifice this land: Destroy target land."}"#,
    ];

    let compiled = cards
        .iter()
        .map(|card| {
            crate::compile_oracle_fixture(card, &ruleset).expect("composed activated ability")
        })
        .collect::<Vec<_>>();
    assert!(matches!(
        compiled[0].abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            ref card_types,
        } if card_types == &[PermanentType::Artifact]
    ));
    assert!(
        compiled[1].abilities[0]
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| activation.mana_ability)
    );
    assert!(matches!(
        compiled[1].abilities[0].spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Sacrifice(_)]
    ));
    // Node lowering applies one regeneration to the announced target.
    assert!(crate::catalog_builder::display::is_node_lowered(
        &compiled[2].abilities[0]
    ));
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&compiled[2].abilities[0]),
        [crate::compiler_drk_capability_tests::Step::Action(
            vizier_rules::ActionKind::RegenerateObject
        )]
    );
    // Node lowering reads either subtype as one union of the object predicate.
    assert_eq!(
        compiled[3].abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::Any(vec![
                vizier_rules::ObjectPredicate::Subtype(0),
                vizier_rules::ObjectPredicate::Subtype(1),
            ]),
            inputs: ["Djinn", "Efreet"]
                .map(|name| crate::TargetSpecPredicateInput::Subtype(name.to_owned()))
                .to_vec(),
        }
    );
    assert!(
        compiled[4].abilities[0]
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| {
                activation.taps_source
                    && activation.source_disposition
                        == crate::ActivationSourceDisposition::Sacrifice
            })
    );
    crate::compiler_additional_cost_tests::assert_night_soil_and_orcish_spy_support();
}

pub(crate) fn target_contract_source(subtype: Option<&str>) -> String {
    let target = subtype.map_or_else(
        || "creature".to_owned(),
        |subtype| format!("{subtype} creature"),
    );
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009801",
        "name": "Generic Target Tutor", "layout": "normal", "mana_cost": "{W}",
        "type_line": "Creature — Human Cleric",
        "power": "1", "toughness": "2",
        "oracle_text": format!("{{1}}{{W}}: Target {target} gets +1/+0 until end of turn.")
    })
    .to_string()
}

#[test]
fn creature_target_qualifiers_lower_to_the_object_predicate_or_fail_closed() {
    use vizier_rules::ObjectPredicate;
    let ruleset = default_ruleset().unwrap();
    let creature = || ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit());
    let legendary = || ObjectPredicate::Supertype(crate::Supertype::Legendary.runtime_tag());
    let elf = || ObjectPredicate::Subtype(0);
    // Node lowering reads each qualifier it knows into one conjunction.
    for (qualifier, predicate, inputs) in [
        (
            "legendary red",
            vec![
                creature(),
                legendary(),
                ObjectPredicate::Colors(crate::ManaColor::Red.runtime_bit()),
            ],
            vec![],
        ),
        (
            "tapped legendary",
            vec![creature(), legendary(), ObjectPredicate::Tapped],
            vec![],
        ),
        (
            "snow Elf",
            vec![
                creature(),
                elf(),
                ObjectPredicate::Supertype(crate::Supertype::Snow.runtime_tag()),
            ],
            vec!["Elf"],
        ),
        (
            "Elf legendary",
            vec![creature(), elf(), legendary()],
            vec!["Elf"],
        ),
        (
            "Forest",
            vec![creature(), ObjectPredicate::Subtype(0)],
            vec!["Forest"],
        ),
        (
            "Elf or Druid",
            vec![
                creature(),
                ObjectPredicate::Any(vec![
                    ObjectPredicate::Subtype(0),
                    ObjectPredicate::Subtype(1),
                ]),
            ],
            vec!["Druid", "Elf"],
        ),
    ] {
        let source = target_contract_source(Some(qualifier));
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        assert!(compiled.abilities[0].display.is_some());
        assert_eq!(
            compiled.abilities[0].spec.targets[0].predicate,
            TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: ObjectPredicate::All(predicate),
                inputs: inputs
                    .into_iter()
                    .map(|name| crate::TargetSpecPredicateInput::Subtype(name.to_owned()))
                    .collect(),
            },
            "{qualifier}"
        );
    }
    // A capitalized supertype, a keyword, an unknown type and a
    // hyphenated negation stay refused.
    for qualifier in [
        "Legendary Red",
        "Flying Elf",
        "Imaginary",
        "non-legendary Soldier",
        "non-Imaginary Soldier",
    ] {
        let source = target_contract_source(Some(qualifier));
        assert!(
            crate::compile_oracle_fixture(&source, &ruleset).is_err(),
            "unsupported target qualifier was admitted: {qualifier}"
        );
    }
}

#[test]
fn target_creature_subtypes_preserve_conjunction() {
    use crate::{ReminderPolicy, RulesTextRenderer};
    let ruleset = default_ruleset().unwrap();
    for subtype in [
        Some("Dwarf"),
        Some("Soldier"),
        Some("Wall"),
        Some("Dwarf Soldier"),
        None,
    ] {
        let source = target_contract_source(subtype);
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        // Each subtype is one more term of the creature conjunction.
        let names = subtype.map_or_else(Vec::new, |subtype| {
            subtype.split_whitespace().collect::<Vec<_>>()
        });
        let creature =
            vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit());
        let expected = if names.is_empty() {
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        } else {
            TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: vizier_rules::ObjectPredicate::All(
                    std::iter::once(creature)
                        .chain((0..names.len()).map(|index| {
                            vizier_rules::ObjectPredicate::Subtype(u16::try_from(index).unwrap())
                        }))
                        .collect(),
                ),
                inputs: names
                    .iter()
                    .map(|name| crate::TargetSpecPredicateInput::Subtype((*name).to_owned()))
                    .collect(),
            }
        };
        assert_eq!(
            compiled.abilities[0].spec.targets[0].predicate, expected,
            "{subtype:?}"
        );
        for ability in &compiled.abilities {
            ruleset.verify(&ability.program).unwrap();
            assert!(
                !ability
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(op, Operation::NativeCall { .. }))
            );
        }
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled.clone()], &linked).unwrap();
        let text = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .unwrap();
        let rendered_source: serde_json::Value = serde_json::from_str(&source).unwrap();
        assert_eq!(text, rendered_source["oracle_text"].as_str().unwrap());
    }
}

pub(crate) fn compile_activation_fixture(oracle: &str, type_line: &str) -> crate::CompiledCard {
    crate::compile_oracle_fixture(
        &activation_fixture_source(oracle, type_line),
        &default_ruleset().expect("ruleset"),
    )
    .unwrap_or_else(|error| panic!("{oracle}: {error:?}"))
}

fn activation_fixture_source(oracle: &str, type_line: &str) -> String {
    let creature = type_line.starts_with("Creature");
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000001263",
        "name": "Generic Activation Subject", "layout": "normal", "mana_cost": "{2}",
        "type_line": type_line, "oracle_text": oracle,
        "power": if creature { Some("2") } else { None },
        "toughness": if creature { Some("3") } else { None },
    })
    .to_string()
}

pub(crate) fn activation_cost_source(cost: &str, effect: &str, identity: u32) -> String {
    serde_json::json!({
        "oracle_id": format!("00000000-0000-4000-8000-{identity:012}"),
        "name": format!("Generic Cost Device {identity}"),
        "layout": "normal", "mana_cost": "{2}", "type_line": "Artifact",
        "oracle_text": format!("{cost}: {effect}"),
    })
    .to_string()
}

#[test]
fn target_pump_preserves_source_disposition_without_card_identity() {
    use crate::ActivationSourceDisposition::{Exile, None as NoDisposition, Sacrifice};
    let ruleset = default_ruleset().expect("ruleset");
    for (target, power, toughness, duration_text, duration) in [
        (
            "Target creature",
            2,
            2,
            "until end of turn",
            EffectDuration::UntilEndOfTurn,
        ),
        (
            "Target creature with flying",
            -2,
            0,
            "until end of turn",
            EffectDuration::UntilEndOfTurn,
        ),
        (
            "Target creature you control",
            2,
            2,
            "for as long as this artifact remains tapped",
            EffectDuration::WhileSourceRemainsTapped,
        ),
    ] {
        let effect = format!("{target} gets {power:+}/{toughness:+} {duration_text}.");
        for (suffix, disposition) in [
            ("", NoDisposition),
            (", Sacrifice this artifact", Sacrifice),
            (", Exile this artifact", Exile),
        ] {
            let source = activation_cost_source(&format!("{{1}}, {{T}}{suffix}"), &effect, 862);
            let control = compile_json_line(&source, &ruleset).expect("source-cost pump");
            let expected = crate::compiler_continuous_effect::duration_kind(duration.clone());
            assert!(
                control.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(op,
                Operation::ConstDuration { value, .. } if value == &expected))
            );
            assert_eq!(
                crate::compiler_drk_capability_tests::steps(&control.abilities[0]),
                [
                    Step::Int(power),
                    Step::Int(toughness),
                    Step::Action(vizier_rules::ActionKind::CreateContinuousEffect),
                ]
            );
            assert_eq!(control.abilities[0].spec.targets.len(), 1);
            let target_spec = &control.abilities[0].spec.targets[0];
            assert_eq!(
                (
                    target_spec.minimum,
                    target_spec.maximum,
                    target_spec.distinct
                ),
                (1, 1, true)
            );
            assert_eq!(target_spec.chooser, crate::TargetChooser::AbilityController);
            let activation = control.abilities[0].spec.activation.as_ref().unwrap();
            assert_eq!(activation.source_disposition, disposition);
            assert_eq!(
                activation.mana_cost.as_ref().unwrap().symbols,
                [crate::ManaSymbol::Generic(1)]
            );
            assert!(activation.taps_source);
            assert!(!activation.mana_ability);
            assert!(control.abilities[0].spec.additional_costs.is_empty());
            ruleset.verify(&control.abilities[0].program).unwrap();
        }
    }
    crate::compiler_ice_tests::hecatomb_compiler_assertions();
    crate::compiler_activated_keyword_tests::assert_targeted_keyword_and_combined_self_effect_clauses();
}

#[test]
fn source_disposition_survives_shared_activation_effect_routes() {
    use crate::ActivationSourceDisposition::{Exile, None as NoDisposition, Sacrifice};
    use vizier_rules::{ActionKind, ProposalKind};
    let ruleset = default_ruleset().expect("ruleset");
    for (effect, expected, upkeep_limit) in [
        ("Draw a card.", Step::Event(ProposalKind::Draw), false),
        (
            "Draw two cards, then discard a card.",
            Step::Action(ActionKind::DrawThenDiscardChosen),
            false,
        ),
        (
            "This artifact deals 2 damage to any target.",
            Step::Event(ProposalKind::Damage),
            false,
        ),
        (
            "It deals 1 damage to any target and 1 damage to any target of an opponent's choice.",
            Step::Event(ProposalKind::Damage),
            false,
        ),
        (
            "Target creature gains flying until end of turn.",
            Step::Action(ActionKind::CreateContinuousEffect),
            false,
        ),
        (
            "Tap target creature.",
            Step::Event(ProposalKind::TapState),
            false,
        ),
        (
            "Destroy target artifact.",
            Step::Action(ActionKind::DestroyObject),
            false,
        ),
        (
            "Return target creature to its owner's hand.",
            Step::Event(ProposalKind::ZoneMove),
            false,
        ),
        (
            "Add one mana of any color.",
            Step::Action(ActionKind::AddValidatedResource),
            false,
        ),
        (
            "Untap this artifact. Activate only during your upkeep and only once each turn.",
            Step::Event(ProposalKind::TapState),
            true,
        ),
    ] {
        for (suffix, disposition) in [
            ("", NoDisposition),
            (", Sacrifice this artifact", Sacrifice),
            (", Exile this artifact", Exile),
        ] {
            let source = activation_cost_source(&format!("{{1}}, {{T}}{suffix}"), effect, 864);
            let card =
                crate::compile_oracle_fixture(&source, &ruleset).expect("shared source cost");
            assert!(
                crate::compiler_drk_capability_tests::steps(&card.abilities[0]).contains(&expected)
            );
            ruleset.verify(&card.abilities[0].program).unwrap();
            let activation = card.abilities[0].spec.activation.as_ref().unwrap();
            assert_eq!(activation.source_disposition, disposition);
            assert!(activation.taps_source);
            assert_eq!(
                activation.mana_cost,
                Some(crate::ManaCostExpr {
                    symbols: vec![crate::ManaSymbol::Generic(1)],
                })
            );
            if expected == Step::Action(ActionKind::AddValidatedResource) {
                assert!(activation.mana_ability);
                assert_eq!(
                    activation.mana_kind_choices,
                    vec![
                        crate::ManaColor::White,
                        crate::ManaColor::Blue,
                        crate::ManaColor::Black,
                        crate::ManaColor::Red,
                        crate::ManaColor::Green,
                    ]
                );
            } else if upkeep_limit {
                assert_eq!(
                    activation.timing,
                    ActivationTiming::during_step(TriggerStep::Upkeep, true)
                );
                assert_eq!(activation.tracking, ActivationTracking::OnceEachTurn);
            }
        }
    }
    for (identity, cost, effect, predicate, life_cost, taps_source) in [
        (
            880,
            "{T}, Pay 1 life",
            "Counter target black spell.",
            TargetSpecPredicate::spell_color(crate::ManaColor::Black),
            Some(1),
            true,
        ),
        (
            881,
            "{U}",
            "Counter target spell that targets this creature.",
            TargetSpecPredicate::SpellTargetingSource,
            None,
            false,
        ),
    ] {
        let card = crate::compile_oracle_fixture(
            &activation_cost_source(cost, effect, identity),
            &ruleset,
        )
        .expect("counter activation");
        let activation = card.abilities[0]
            .spec
            .activation
            .as_ref()
            .expect("activation");
        assert_eq!(
            card.abilities[0].spec.additional_costs,
            life_cost
                .map(|value| {
                    AdditionalCostSpec::PayLife(crate::NumberExpr::Constant(i64::from(value)))
                })
                .into_iter()
                .collect::<Vec<_>>()
        );
        assert_eq!(activation.taps_source, taps_source);
        assert_eq!(card.abilities[0].spec.targets[0].predicate, predicate);
        assert!(
            card.abilities[0]
                .program
                .operations
                .iter()
                .any(|op| matches!(
                    op,
                    Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::CounterStackObject,
                        ..
                    }
                ))
        );
    }
    drk_assigned_activated_abilities_compile_to_typed_effects();
}

include!("compiler_activated_source_disposition_tests.rs");
include!("compiler_activated_drk_tests.rs");

#[path = "compiler_activated_cost_assertions.rs"]
pub(crate) mod cost_assertions;
include!("compiler_activated_target_constraint_tests.rs");

#[path = "compiler_activated_tinder_tests.rs"]
mod tinder;

#[test]
fn printed_knight_of_the_last_breath_preserves_sacrifice_filter_and_afterlife() {
    let source = serde_json::json!({
        "oracle_id": "67791323-bf21-4c72-bf57-32197d3d5775",
        "name": "Knight of the Last Breath",
        "layout": "normal", "mana_cost": "{5}{W}{B}",
        "type_line": "Creature — Giant Knight", "power": "4", "toughness": "4",
        "oracle_text": "{3}, Sacrifice another nontoken creature: Create a 1/1 white and black Spirit creature token with flying.\nAfterlife 3 (When this creature dies, create three 1/1 white and black Spirit creature tokens with flying.)",
        "keywords": ["Afterlife"]
    }).to_string();
    let rules = default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(&source, &rules).expect("exact printed abilities");
    let activated = card
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
        .unwrap();
    assert_eq!(
        activated
            .spec
            .activation
            .as_ref()
            .unwrap()
            .mana_cost
            .as_ref()
            .unwrap()
            .symbols,
        [crate::ManaSymbol::Generic(3)]
    );
    assert!(matches!(activated.spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Sacrifice(TargetSpecPredicate::PermanentCharacteristics {
            required_types, nontoken: true, exclude_source: true, ..
        })] if required_types == &[PermanentType::Creature]));
    let afterlife = card
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Triggered)
        .unwrap();
    for (ability, quantity) in [(activated, 1), (afterlife, 3)] {
        use vizier_rules::{Operation, ProposalKind};
        assert!(matches!(ability.tokens.as_slice(), [token]
            if token.colors == [crate::ManaColor::White, crate::ManaColor::Black]
                && token.subtypes == ["Spirit"] && token.power == 1 && token.toughness == 1
                && token.keywords == [crate::GrantedKeyword::Flying]));
        assert!(
            ability
                .program
                .operations
                .windows(2)
                .any(|ops| matches!(ops,
            [Operation::ConstInt { out, value },
             Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs }]
            if *value == quantity && inputs.last() == Some(out)))
        );
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("typed catalog admission");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::Standard)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);

    let renamed = source
        .replace(
            "Knight of the Last Breath",
            "Generic Nontoken Sacrifice Subject",
        )
        .replace(
            "67791323-bf21-4c72-bf57-32197d3d5775",
            "00000000-0000-4000-8000-000000000941",
        );
    crate::compile_oracle_fixture(&renamed, &rules).expect("lowering does not depend on identity");
}

#[test]
fn citys_blessing_gates_ordered_sacrifice_life_and_draw_for_any_name() {
    let ruleset = default_ruleset().unwrap();
    let source = serde_json::json!({
        "oracle_id": "48b84b58-1a06-4bb4-be1f-ad3ca69e66dc",
        "name": "Orazca Relic",
        "layout": "normal",
        "mana_cost": "{3}",
        "type_line": "Artifact",
        "keywords": ["Ascend"],
        "oracle_text": "Ascend (If you control ten or more permanents, you get the city's blessing for the rest of the game.)\n{T}: Add {C}.\n{T}, Sacrifice this artifact: You gain 3 life and draw a card. Activate only if you have the city's blessing."
    });
    let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset)
        .expect("complete Orazca Relic Oracle source");
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.spec.activation.as_ref().is_some_and(|activation| {
                activation.conditions.iter().any(|condition| {
                    condition.value == ActivationConditionValue::ActivatorHasCitysBlessing
                })
            })
        })
        .expect("city's blessing gated activation");
    let activation = ability.spec.activation.as_ref().unwrap();
    assert!(activation.taps_source);
    assert_eq!(
        activation.source_disposition,
        crate::ActivationSourceDisposition::Sacrifice
    );
    assert_eq!(
        activation.conditions,
        [ActivationCondition {
            value: ActivationConditionValue::ActivatorHasCitysBlessing,
            comparison: IntegerComparison::GreaterThanOrEqual,
            operand: 1,
        }]
    );
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(ability),
        [
            Step::Int(3),
            Step::Event(vizier_rules::ProposalKind::LifeChange),
            Step::Int(1),
            Step::Event(vizier_rules::ProposalKind::Draw),
        ]
    );
    let proposals = ability
        .program
        .operations
        .iter()
        .filter_map(|op| match op {
            Operation::ProposeEvent { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        proposals,
        [
            vizier_rules::ProposalKind::LifeChange,
            vizier_rules::ProposalKind::Draw
        ]
    );
    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence)
        .expect("compile actual printed cardpack");
    let packed = crate::load_cardpack(&bytes).expect("admit printed cardpack");
    assert!(
        packed.catalog.abilities.iter().any(|entry| {
            entry.activation.as_ref().is_some_and(|activation| {
                activation.conditions.iter().any(|condition| {
                    condition.value == ActivationConditionValue::ActivatorHasCitysBlessing
                })
            })
        }),
        "packed card retains its activation condition"
    );
    assert_eq!(crate::encode_cardpack(&packed).unwrap(), bytes);
    let mut renamed = source;
    renamed["name"] = serde_json::json!("Another Blessing Relic");
    let renamed = crate::compile_oracle_fixture(&renamed.to_string(), &ruleset)
        .expect("renamed same-text card compiles");
    assert!(
        renamed
            .abilities
            .iter()
            .any(|other| other.spec == ability.spec)
    );
}
