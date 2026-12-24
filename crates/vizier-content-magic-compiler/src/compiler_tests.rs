#[path = "compiler_basic_land_mana_tests.rs"]
mod basic_land_mana_tests;
use super::{
    AbilityAst, CardSource, CoverageStatus, GrantedKeyword, KeywordConstraint, ManaColor,
    PermanentSelector, PermanentType, StructuredAbility, UnsupportedReason, audit_oracle_fixtures,
    compile_json_line, compile_structured_card, default_ruleset,
};
use crate::{BasicLandType, ManaSymbol, TargetSpecPredicate};
#[path = "compiler_test_support.rs"]
mod compiler_test_support;
use compiler_test_support::{destroy_all_ast, targeted_destroy_ast};
include!("compiler_target_player_tests.rs");
include!("compiler_zone_move_tests.rs");
include!("compiler_continuous_effect_tests.rs");
include!("compiler_mass_damage_tests.rs");
include!("compiler_admission_tests.rs");
#[path = "compiler_validation_tests.rs"]
mod validation_tests;
const VERTICAL_SLICE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));
#[test]
fn structured_and_oracle_families_compile_without_card_whitelists() {
    crate::compiler_activated::assert_aura_foundation();
    crate::compiler_paid_flash::tests::mana_flash_lowers_renders_and_roundtrips_with_spell_and_permanent_bodies();
    assert_artifact_control_modifier_roundtrip();
    crate::compiler_behold::tests::assert_foundation();
    assert_integrated_packet_contracts();
    crate::compiler_discover_tests::generic_discover_compiles_renders_and_roundtrips();
    crate::compiler_discover_tests::discover_limits_and_program_kinds_are_typed();
    crate::compiler_discover_tests::discover_rejects_near_misses_and_unmodeled_guards();
    crate::compiler_learn::tests::assert_foundation();
    crate::compiler_waterbend::tests::assert_foundation();
    crate::compiler_waterbend_cast::tests::casting_cost_composes_with_keywords_and_entry_and_roundtrips();
    crate::compiler_waterbend_cast::tests::casting_cost_requires_its_whole_printed_generic_cost();
    crate::compiler_aura::assert_color_or_aura_support();
    crate::compiler_static::assert_assigned_attached_aura_support();
    crate::compiler_static_power_toughness::assert_attached_graveyard_count_support();
    let ruleset = default_ruleset().expect("ruleset");
    let cards = [
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000001","name":"Any Bolt","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Any Bolt deals 3 damage to any target."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000002","name":"Any Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000003","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","produced_mana":["G"]}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000005","name":"Twin Spark","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Twin Spark deals 1 damage to each of two targets."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000008","name":"Any Land Destruction","layout":"normal","mana_cost":"{2}{R}","type_line":"Sorcery","oracle_text":"Destroy target land."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000009","name":"Any Artifact Destruction","layout":"normal","mana_cost":"{1}{R}","type_line":"Instant","oracle_text":"Destroy target artifact."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000000a","name":"Any Disenchant","layout":"normal","mana_cost":"{1}{W}","type_line":"Instant","oracle_text":"Destroy target artifact or enchantment."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000000e","name":"Any Lace","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Target spell or permanent becomes blue."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000000f","name":"Any Recall","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Target player draws three cards."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000010","name":"Any Armageddon","layout":"normal","mana_cost":"{3}{W}","type_line":"Sorcery","oracle_text":"Destroy all lands."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000011","name":"Any Tsunami","layout":"normal","mana_cost":"{3}{G}","type_line":"Sorcery","oracle_text":"Destroy all Islands."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000012","name":"Any Unsummon","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Return target creature to its owner's hand."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000013","name":"Any Raise Dead","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"Return target creature card from your graveyard to your hand."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000014","name":"Any Regrowth","layout":"normal","mana_cost":"{1}{G}","type_line":"Sorcery","oracle_text":"Return target card from your graveyard to your hand."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000015","name":"Any Resurrection","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Sorcery","oracle_text":"Return target creature card from your graveyard to the battlefield."}"#,
    ];
    for card in cards {
        let compiled = compile_json_line(card, &ruleset).expect("supported card family");
        assert!(matches!(
            compiled.coverage.status,
            CoverageStatus::Parsed | CoverageStatus::Native
        ));
    }
    crate::compiler_leg_capability_tests::leg_counter_targets_keep_their_distinct_typed_predicates(
    );
    crate::compiler_leg_capability_tests::leg_repeated_permanent_choice_and_target_color_render_from_typed_ir();
}
#[test]
fn coverage_audit_keeps_supported_and_unsupported_cards() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = concat!(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000001","name":"Bear","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"2"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000002","name":"Future","layout":"normal","type_line":"Instant","oracle_text":"Take an unsupported action."}"#,
    );
    let report = audit_oracle_fixtures(source, &ruleset);
    assert_eq!(report.cards.len(), 2);
    assert_eq!(report.by_status.get(&CoverageStatus::Parsed), Some(&1));
    assert_eq!(report.by_status.get(&CoverageStatus::Unsupported), Some(&1));
    assert_eq!(
        report.by_reason.get(&UnsupportedReason::UnsupportedSyntax),
        Some(&1)
    );
}
#[test]
fn dual_land_gets_each_intrinsic_basic_land_mana_ability() {
    basic_land_mana_tests::dual_land_contract();
}
#[test]
fn counted_colorless_mana_compiles_as_one_typed_ability() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002d","name":"Any Ring","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}: Add {C}{C}."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("counted mana ability");
    // Node lowering: one mana ability whose program adds both mana.
    assert_eq!(compiled.abilities.len(), 1);
    assert!(crate::catalog_builder::display::is_node_lowered(
        &compiled.abilities[0]
    ));
    assert!(
        compiled.abilities[0]
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| activation.mana_ability)
    );
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ConstInt { value, .. },
            vizier_rules::Operation::ConstInt { value: 2, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::AddResource,
                ..
            },
            vizier_rules::Operation::Return,
        ] if *value == ManaColor::Colorless as i64
    ));
    let spell = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002e","name":"Any Ritual","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"Add {B}{B}{B}."}"#;
    let compiled = crate::compile_oracle_fixture(spell, &ruleset).expect("controller mana spell");
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ConstInt { value, .. },
            vizier_rules::Operation::ConstInt { value: 3, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::AddResource,
                ..
            },
            vizier_rules::Operation::Return,
        ] if *value == ManaColor::Black as i64
    ));
}
#[test]
fn any_color_mana_compiles_as_one_typed_choice_ability() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"d3a0b660-358c-41bd-9cd2-41fbf3491b1a","name":"Birds of Paradise","layout":"normal","mana_cost":"{G}","type_line":"Creature — Bird","oracle_text":"Flying\n{T}: Add one mana of any color.","power":"0","toughness":"1","keywords":["Flying"],"produced_mana":["B","G","R","U","W"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("any-color mana ability");
    // The keyword line and the mana ability lower through nodes. The
    // program adds one mana of the chosen kind.
    assert_eq!(compiled.abilities.len(), 1);
    let activation = compiled.abilities[0].spec.activation.as_ref().unwrap();
    assert!(activation.mana_ability && activation.taps_source);
    assert_eq!(activation.mana_kind_choices, ManaColor::ALL);
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ConstInt { value: 1, .. },
            vizier_rules::Operation::ConstInt {
                value: vizier_rules::RESOURCE_VALIDATION_NONE,
                ..
            },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::AddValidatedResource,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));
    let paid = r#"{"oracle_id":"eb228a6c-bceb-45c3-a258-3f209682e1c6","name":"Celestial Prism","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{2}, {T}: Add one mana of any color.","produced_mana":["B","G","R","U","W"]}"#;
    let compiled =
        crate::compile_oracle_fixture(paid, &ruleset).expect("paid any-color mana ability");
    // Node lowering owns the paid ability: the catalog reads its kinds from
    // the activation and its amount from the program.
    let ability = &compiled.abilities[0];
    assert!(crate::catalog_builder::display::is_node_lowered(ability));
    let activation = ability
        .spec
        .activation
        .as_ref()
        .expect("activated mana ability");
    assert!(
        activation
            .mana_cost
            .as_ref()
            .is_some_and(|cost| cost.symbols == [ManaSymbol::Generic(2)])
    );
    assert!(activation.mana_ability && activation.taps_source);
    assert_eq!(
        activation.source_disposition,
        crate::ActivationSourceDisposition::None
    );
    assert_eq!(activation.mana_kind_choices, ManaColor::ALL);
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(ability),
        [
            crate::compiler_drk_capability_tests::Step::Int(1),
            crate::compiler_drk_capability_tests::Step::Int(vizier_rules::RESOURCE_VALIDATION_NONE),
            crate::compiler_drk_capability_tests::Step::Action(
                vizier_rules::ActionKind::AddValidatedResource
            ),
        ]
    );
    let sacrificed = r#"{"oracle_id":"5089ec1a-f881-4d55-af14-5d996171203b","name":"Black Lotus","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}, Sacrifice this artifact: Add three mana of any one color.","produced_mana":["B","G","R","U","W"]}"#;
    let compiled =
        crate::compile_oracle_fixture(sacrificed, &ruleset).expect("sacrificed mana ability");
    let ability = &compiled.abilities[0];
    assert!(crate::catalog_builder::display::is_node_lowered(ability));
    let activation = ability
        .spec
        .activation
        .as_ref()
        .expect("activated mana ability");
    assert!(activation.mana_cost.is_none() && activation.taps_source);
    assert_eq!(
        activation.source_disposition,
        crate::ActivationSourceDisposition::Sacrifice
    );
    assert_eq!(activation.mana_kind_choices, ManaColor::ALL);
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(ability),
        [
            crate::compiler_drk_capability_tests::Step::Int(3),
            crate::compiler_drk_capability_tests::Step::Int(vizier_rules::RESOURCE_VALIDATION_NONE),
            crate::compiler_drk_capability_tests::Step::Action(
                vizier_rules::ActionKind::AddValidatedResource
            ),
        ]
    );
}
#[test]
fn targeted_and_controller_damage_compile_as_one_typed_program() {
    crate::compiler_damage_draw::tests::assert_damage_draw_contract();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002f","name":"Any Backlash","layout":"normal","mana_cost":"{2}{U}","type_line":"Instant","oracle_text":"Any Backlash deals 4 damage to any target and 2 damage to you."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("compound damage spell");
    let ability = &compiled.abilities[0];
    assert!(matches!(
        ability.program.parameters.as_slice(),
        [target, controller]
            if target.value_type == vizier_rules::ValueType::Target
                && controller.value_type == vizier_rules::ValueType::Player
    ));
    let vizier_rules::Operation::Simultaneous {
        maximum: 2,
        operations,
    } = &ability.program.operations[3]
    else {
        panic!("compound damage must be simultaneous");
    };
    for expected in [4, 2] {
        assert!(
            ability
                .program
                .operations
                .iter()
                .chain(operations.iter())
                .any(|op| matches!(
                    op, vizier_rules::Operation::ConstInt { value, .. } if *value == expected
                ))
        );
    }
    assert_eq!(
        operations
            .iter()
            .filter(|operation| matches!(
                operation,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Damage,
                    ..
                }
            ))
            .count(),
        2
    );
}
#[test]
fn extra_turn_compiles_without_a_card_specific_rule() {
    use crate::oracle_node::CompilePath;
    crate::compiler_voting::tests::assert_voting_compiles();
    crate::compiler_voting_per_ballot::tests::spell_payoffs_compile_and_render();
    crate::compiler_voting_per_ballot::tests::generic_counter_life_and_token_ballots_scale_and_render();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000030","name":"Any Temporal Step","layout":"normal","mana_cost":"{1}{U}","type_line":"Sorcery","oracle_text":"Take an extra turn after this one."}"#;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = serde_json::from_str(source).unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let card = result.expect("extra-turn spell");
    let ability = &card.abilities[0];
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::GrantExtraTurn,
            ..
        }
    )));
}
include!("compiler_structured_cost_tests.rs");

#[test]
fn structured_destroy_type_sets_are_normalized_and_must_be_unique() {
    let ruleset = default_ruleset().expect("ruleset");
    for permanent_types in [Vec::new(), vec![PermanentType::Land, PermanentType::Land]] {
        let source = serde_json::from_str::<CardSource>(
            r#"{"oracle_id":"00000000-0000-0000-0000-00000000000b","name":"Typed Destroy","layout":"normal","type_line":"Instant"}"#,
        )
        .expect("source");
        let abilities = [StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast: targeted_destroy_ast(
                crate::TargetSpecPredicate::PermanentTypes(permanent_types),
                true,
            ),
        }];
        let coverage = compile_structured_card(source, &abilities, &ruleset)
            .expect_err("noncanonical target type set");
        assert_eq!(
            coverage.diagnostics[0].reason,
            UnsupportedReason::InvalidSource
        );
    }
    let source = serde_json::from_str::<CardSource>(
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000000b","name":"Typed Destroy","layout":"normal","type_line":"Instant"}"#,
    )
    .expect("source");
    let abilities = [StructuredAbility {
        face_index: 0,
        ordinal: 0,
        ast: targeted_destroy_ast(
            crate::TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Land,
                PermanentType::Artifact,
            ]),
            true,
        ),
    }];
    let compiled =
        compile_structured_card(source, &abilities, &ruleset).expect("normalized type set");
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::PermanentTypes(permanent_types)
            if permanent_types == &[PermanentType::Artifact, PermanentType::Land]
    ));
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ValidateTarget { .. },
            vizier_rules::Operation::ConstBool { value: true, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DestroyObject,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));
    let any_permanent = r#"{"oracle_id":"00000000-0000-0000-0000-00000000001b","name":"Any Twister","layout":"normal","mana_cost":"{4}{G}{G}","type_line":"Sorcery","oracle_text":"Destroy target permanent."}"#;
    let compiled =
        crate::compile_oracle_fixture(any_permanent, &ruleset).expect("any permanent destruction");
    assert_eq!(
        compiled.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::Permanent
    );
    let near_miss = any_permanent.replace(
        "Destroy target permanent.",
        "Destroy target permanent card.",
    );
    assert_eq!(
        audit_oracle_fixtures(&near_miss, &ruleset).cards[0].status,
        CoverageStatus::Unsupported
    );

    for subtypes in [
        Vec::new(),
        vec![BasicLandType::Island, BasicLandType::Island],
    ] {
        let source = serde_json::from_str::<CardSource>(
            r#"{"oracle_id":"00000000-0000-0000-0000-00000000000c","name":"Typed Mass Destroy","layout":"normal","type_line":"Sorcery"}"#,
        )
        .expect("source");
        let abilities = [StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast: destroy_all_ast(PermanentSelector::BasicLandTypes(subtypes), true),
        }];

        let coverage = compile_structured_card(source, &abilities, &ruleset)
            .expect_err("noncanonical subtype selector");
        assert_eq!(
            coverage.diagnostics[0].reason,
            UnsupportedReason::InvalidSource
        );
    }
}
#[test]
fn mass_destruction_compiles_to_untargeted_typed_actions() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000028","name":"Any Armageddon","layout":"normal","mana_cost":"{3}{W}","type_line":"Sorcery","oracle_text":"Destroy all lands."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("mass destruction");
    let ability = &compiled.abilities[0];
    assert!(
        !ability
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation, vizier_rules::Operation::ValidateTarget { .. }))
    );

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000029","name":"Any Tsunami","layout":"normal","mana_cost":"{3}{G}","type_line":"Sorcery","oracle_text":"Destroy all Islands."}"#;
    let current = crate::compile_oracle_fixture(source, &ruleset).unwrap();
    let node = &current.abilities[0];
    assert!(node.display.is_some());
    let operations = &node.program.operations;
    assert!(operations.iter().any(
        |op| matches!(op, vizier_rules::Operation::ConstSubtype { value, .. } if value == "Island")
    ));
    assert!(node.spec.targets.is_empty());
    assert!(operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::SelectMatching {
            predicate: vizier_rules::ObjectPredicate::Subtype(0),
            ..
        }
    )));
    assert!(operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::DestroyObjects,
            ..
        }
    )));
}

#[test]
fn nonregenerable_destruction_preserves_typed_flag() {
    let ruleset = default_ruleset().expect("ruleset");
    let wrath = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002a","name":"Any Wrath","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Sorcery","oracle_text":"Destroy all creatures. They can't be regenerated."}"#;
    let compiled =
        crate::compile_oracle_fixture(wrath, &ruleset).expect("nonregenerable mass destruction");
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ConstBool { value: false, .. }
            ))
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::DestroyObjects,
                    ..
                }
            ))
    );

    let crumble = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002d","name":"Any Crumble","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Destroy target artifact. It can't be regenerated. That artifact's controller gains life equal to its mana value."}"#;
    let compiled =
        crate::compile_oracle_fixture(crumble, &ruleset).expect("destroy and mana-value life");
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::Query {
                        kind: vizier_rules::QueryKind::TargetManaValue,
                        ..
                    }
                )
            })
    );
    assert!(
        crate::compile_oracle_fixture(&crumble.replace("mana value", "mana cost"), &ruleset,)
            .is_err()
    );

    let tunnel = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002b","name":"Any Tunnel","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Destroy target Wall. It can't be regenerated."}"#;
    let compiled =
        crate::compile_oracle_fixture(tunnel, &ruleset).expect("nonregenerable Wall destruction");
    assert_eq!(
        compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::Subtype(0),
            inputs: vec![crate::TargetSpecPredicateInput::Subtype("Wall".to_owned())],
        }
    );
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ValidateTarget { .. },
            vizier_rules::Operation::ConstBool { value: false, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DestroyObject,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));

    let terror = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002c","name":"Any Terror","layout":"normal","mana_cost":"{1}{B}","type_line":"Instant","oracle_text":"Destroy target nonartifact, nonblack creature. It can't be regenerated."}"#;
    let compiled =
        crate::compile_oracle_fixture(terror, &ruleset).expect("constrained destruction");
    assert_eq!(
        compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::All(vec![
                vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                vizier_rules::ObjectPredicate::Not(Box::new(
                    vizier_rules::ObjectPredicate::CardTypes(PermanentType::Artifact.runtime_bit(),),
                )),
                vizier_rules::ObjectPredicate::Not(Box::new(
                    vizier_rules::ObjectPredicate::Colors(ManaColor::Black.runtime_bit()),
                )),
            ]),
            inputs: Vec::new(),
        }
    );

    crate::compiler_destroy_then_draw_tests::destruction_cantrips_compile_as_one_ordered_spell();
}

#[test]
fn recognized_combat_keywords_are_admitted_by_name() {
    crate::compiler_living_metal::tests::oracle_living_metal_round_trips_without_vehicle_or_keyword_metadata();
    crate::compiler_exploit::tests::assert_exploit_contracts();
    crate::compiler::spell_cantrip::composition_tests::temporary_targeted_spell_and_draw_compile_as_one_spell_effect();
    crate::compiler_shadow_tests::shadow_oracle_forms_compile_and_render();
    crate::compiler_shadow_tests::shadow_grants_use_the_typed_keyword();
    crate::compiler_shadow_tests::shadow_near_miss_is_rejected();
    crate::compiler_double_strike_tests::double_strike_oracle_keyword_compiles_and_roundtrips_as_printed();
    crate::compiler_double_strike_tests::double_strike_near_miss_is_not_admitted_as_the_keyword();
    let ruleset = default_ruleset().expect("ruleset");
    for keyword in [
        "Banding",
        "Defender",
        "Fear",
        "First strike",
        "Double strike",
        "Flying",
        "Haste",
        "Menace",
        "Forestwalk",
        "Swampwalk",
        "Reach",
        "Trample",
        "Vigilance",
    ] {
        let card = format!(
            r#"{{"oracle_id":"00000000-0000-0000-0000-000000000020","name":"Striker","layout":"normal","type_line":"Creature — Warrior","power":"2","toughness":"2","oracle_text":"{keyword}","keywords":["{keyword}"]}}"#
        );
        compile_json_line(&card, &ruleset).expect("implemented keyword");
    }

    let grant = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002a","name":"Any Jump","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Target creature gains flying until end of turn."}"#;
    let compiled = compile_json_line(grant, &ruleset).expect("temporary keyword grant");
    // Node lowering compiles the grant and names the keyword it grants.
    assert!(compiled.abilities[0].display.is_some());
    assert_eq!(compiled.abilities[0].keywords, [GrantedKeyword::Flying]);

    let unsupported = r#"{"oracle_id":"00000000-0000-0000-0000-000000000021","name":"Unsupported","layout":"normal","type_line":"Creature — Warrior","power":"2","toughness":"2","keywords":["Ward"]}"#;
    assert!(compile_json_line(unsupported, &ruleset).is_err());
}

#[test]
fn fear_aura_compiles_as_an_attached_keyword_contribution() {
    crate::compiler_activated::target_block_restriction::tests::compiles_target_creature_cant_block_the_ability_source();
    crate::compiler_static::attached_characteristics::granted_activated::tests::parses_attached_power_toughness_and_activated_ability_together();
    crate::compiler_static::attached_characteristics::granted_activated::tests::rejects_a_clause_with_an_unsupported_embedded_ability();
    crate::compiler_granted_ability::attached::tests::parses_activated_ability_granted_to_enchanted_creature();
}

#[test]
fn additional_block_capacity_compiles_as_a_static_restriction() {
    crate::compiler_static_required_blocking::tests::required_blocking_compiles_roundtrips_and_renders();
    crate::compiler_static_unlimited_blocking_tests::unlimited_blocking_compiles_decodes_and_renders();
    crate::compiler_static_flying_blocking_tests::flying_blocking_requirement_compiles_decodes_and_renders();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000097","name":"Any Two-Headed Giant","layout":"normal","mana_cost":"{4}{R}","type_line":"Creature — Giant","oracle_text":"Trample\nThis creature can block an additional creature each combat.","power":"4","toughness":"4","keywords":["Trample"]}"#;
    let (path, compiled) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&serde_json::from_str(source).unwrap(), &ruleset);
    assert_eq!(path, crate::oracle_node::CompilePath::Node);
    let compiled = compiled.expect("additional blocker");
    assert_eq!(compiled.abilities.len(), 1);
    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[0].program),
        Ok(crate::StaticRestriction::AdditionalBlockCapacity { additional: 1 })
    );
}
#[test]
fn compound_keyword_lines_use_structured_keyword_facts() {
    let ruleset = default_ruleset().expect("ruleset");
    let supported = r#"{"oracle_id":"00000000-0000-0000-0000-000000000022","name":"Wall","layout":"normal","type_line":"Creature — Wall","oracle_text":"Defender, flying","power":"1","toughness":"5","keywords":["Flying","Defender"]}"#;
    crate::compile_oracle_fixture(supported, &ruleset).expect("supported compound keyword line");

    let banding = r#"{"oracle_id":"00000000-0000-0000-0000-000000000023","name":"Band","layout":"normal","type_line":"Creature — Bird","oracle_text":"Flying; banding","power":"1","toughness":"1","keywords":["Flying","Banding"]}"#;
    crate::compile_oracle_fixture(banding, &ruleset).expect("flying and banding keyword line");
}

#[test]
fn protection_from_color_compiles_as_a_typed_static_operation() {
    crate::compiler_protection_artifact_tests::artifact_protection_compiles_decodes_and_renders_in_keyword_lists();
    crate::compiler_protection_artifact_tests::artifact_protection_keeps_its_wire_tag_and_zero_input_contract();
    crate::compiler_protection_color_tests::each_color_protection_compiles_to_one_typed_rule_and_renders();
    crate::compiler_keywords_multi_protection_tests::compound_first_strike_and_two_protection_colors_compile_to_typed_effects();
    crate::compiler_keywords_multi_protection_tests::composite_protection_rejects_an_unknown_color(
    );
}

#[test]
fn attached_protection_preserves_only_its_source_aura_attachment() {
    let ruleset = default_ruleset().expect("ruleset");
    for (index, color) in [
        (1, "white"),
        (2, "blue"),
        (3, "black"),
        (4, "red"),
        (5, "green"),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-0000-0000-0000000005{index:02}","name":"Any {color} Ward","layout":"normal","mana_cost":"{{W}}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has protection from {color}. This effect doesn't remove this Aura.","colors":["W"],"keywords":["Enchant"]}}"#
        );
        crate::compile_oracle_fixture(&source, &ruleset).expect("attached protection");
    }
}

#[test]
fn attached_blocker_subtype_restriction_compiles_without_card_identity() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000506","name":"Any Invisible Aura","layout":"normal","mana_cost":"{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature can't be blocked except by Walls.","colors":["U"],"keywords":["Enchant"]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("blocker subtype restriction");

    assert_eq!(compiled.abilities.len(), 2);
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[1].program),
        Ok(crate::StaticOperation::BlockableOnlyByWalls)
    );
}

#[test]
fn unblocked_creature_damage_redirection_compiles_as_a_typed_restriction() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000443","name":"Any Bodyguard","layout":"normal","mana_cost":"{3}{W}{W}","type_line":"Creature — Human","oracle_text":"As long as this creature is untapped, all damage that would be dealt to you by unblocked creatures is dealt to this creature instead.","power":"2","toughness":"5","colors":["W"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("damage redirector");

    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[0].program),
        Ok(crate::StaticRestriction::DamageInterception {
            source: crate::StaticDamageSource::UnblockedCreature,
            recipient: crate::StaticDamageRecipient::Controller,
            condition: crate::StaticDamageCondition::SourceUntapped,
            outcome: crate::StaticDamageOutcome::RedirectToSource,
        })
    );
}

#[test]
fn blocking_creature_pump_uses_a_typed_target_restriction() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000024","name":"Any Blocking Pump","layout":"normal","mana_cost":"{W}","type_line":"Instant","oracle_text":"Target blocking creature gets +7/+7 until end of turn."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("blocking pump");

    // Node lowering compiles the pump: the target is the object predicate
    // and the program is the behavior.
    assert!(compiled.abilities[0].display.is_some());
    assert_eq!(
        compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::All(vec![
                vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                vizier_rules::ObjectPredicate::Blocking,
            ]),
            inputs: Vec::new(),
        }
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::CreateContinuousEffect,
                        ..
                    }
                )
            })
    );
}

#[test]
fn blocking_power_restriction_compiles_without_a_card_identity_branch() {
    crate::compiler_static::assert_colored_block_power_support();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002b","name":"Any Reluctant Blocker","layout":"normal","type_line":"Creature — Orc","oracle_text":"This creature can't block creatures with power 2 or greater.","power":"2","toughness":"2"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("blocking restriction");

    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[0].program),
        Ok(crate::StaticRestriction::CantBlockAttackerPowerAtLeast { minimum_power: 2 })
    );

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000012b","name":"Any Juggernaut","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Juggernaut","oracle_text":"This creature attacks each combat if able.\nThis creature can't be blocked by Walls.","power":"5","toughness":"3"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("intrinsic combat restrictions");
    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[0].program),
        Ok(crate::StaticRestriction::AttacksEachCombatIfAble)
    );
    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[1].program),
        Ok(crate::StaticRestriction::CantBeBlockedByWalls)
    );
}

#[test]
fn island_dependent_creature_clauses_compile_as_shared_typed_abilities() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002c","name":"Any Sea Creature","layout":"normal","type_line":"Creature — Serpent","oracle_text":"This creature can't attack unless defending player controls an Island.\nWhen you control no Islands, sacrifice this creature.","power":"5","toughness":"5"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("Island-dependent creature");
    let state = &compiled.abilities[1];
    assert!(state.display.is_some());
    let trigger = state.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::StateTrigger);
    assert!(matches!(&trigger.observation_condition,
        Some(crate::TriggerObservationCondition::PermanentSet(crate::EffectCondition::Not(guard)))
            if matches!(guard.as_ref(),crate::EffectCondition::ObjectSetNonEmpty(selector)
                if selector.required_subtypes == ["Island"] && selector.controller==Some(crate::EffectRecipient::AbilityController))));
    assert!(state.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::SacrificeObject,
            ..
        }
    )));

    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[0].program),
        Ok(
            crate::StaticRestriction::CantAttackUnlessDefenderControlsBasicLand {
                land_type: crate::BasicLandType::Island,
            }
        )
    );
    let operations = &compiled.abilities[1].program.operations;
    assert!(matches!(
        operations.as_slice(),
        [
            vizier_rules::Operation::ValidateTarget {
                target_spec: vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC,
                ..
            },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::SacrificeObject,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));
    assert!(
        !operations
            .iter()
            .any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );
}

#[test]
fn colored_self_pump_activations_compile_without_card_identity_branches() {
    let ruleset = default_ruleset().expect("ruleset");
    for (index, symbol, power, toughness) in [(1, "U", 1, 0), (2, "B", 1, 1), (3, "R", 0, 1)] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-0000-0000-0000000001{index:02}","name":"Any Shade","layout":"normal","type_line":"Creature — Shade","oracle_text":"{{{symbol}}}: This creature gets +{power}/+{toughness} until end of turn.","power":"1","toughness":"1"}}"#
        );
        let compiled =
            crate::compile_oracle_fixture(&source, &ruleset).expect("self-pump activation");
        // Node lowering: the source's change until end of turn.
        assert!(compiled.abilities[0].spec.targets.is_empty());
        assert_eq!(
            crate::compiler_drk_capability_tests::steps(&compiled.abilities[0]),
            [
                crate::compiler_drk_capability_tests::Step::Int(power),
                crate::compiler_drk_capability_tests::Step::Int(toughness),
                crate::compiler_drk_capability_tests::Step::Action(
                    vizier_rules::ActionKind::CreateContinuousEffect
                ),
            ]
        );
    }
}

#[test]
fn activated_self_flying_compiles_from_reusable_primitives() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000104","name":"Any Balloonist","layout":"normal","type_line":"Creature — Goblin","oracle_text":"{R}: This creature gains flying until end of turn.","power":"1","toughness":"1"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("self-flying activation");

    // Node lowering: the source gains flying and the ability names it.
    assert!(compiled.abilities[0].spec.targets.is_empty());
    assert_eq!(compiled.abilities[0].keywords, [GrantedKeyword::Flying]);
}

#[test]
fn activated_target_banding_compiles_from_reusable_primitives() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000238","name":"Any Banding Helm","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{1}, {T}: Target creature gains banding until end of turn."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("target Banding activation");

    assert!(matches!(
        compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::PermanentTypes(ref types)
            if types.as_slice() == [crate::PermanentType::Creature]
    ));
    assert!(
        compiled.abilities[0]
            .spec
            .activation
            .as_ref()
            .unwrap()
            .taps_source
    );
    assert_eq!(compiled.abilities[0].keywords, [GrantedKeyword::Banding]);
    assert!(
        compiled.abilities[0]
            .continuous_programs
            .iter()
            .any(|program| matches!(
                crate::decode_static_operation(program),
                Ok(crate::StaticOperation::GrantCapturedKeyword { .. })
            ))
    );
}

#[test]
fn activated_unblockable_compiles_without_card_identity_dispatch() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000155","name":"Any Dwarven Guide","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Dwarf Warrior","oracle_text":"{T}: Target creature with power 2 or less can't be blocked this turn.","power":"1","toughness":"1"}"#;
    let node = crate::compile_oracle_fixture(source, &ruleset).expect("unblockable activation");
    assert!(crate::catalog_builder::display::is_node_lowered(
        &node.abilities[0]
    ));
    assert!(
        node.abilities[0]
            .continuous_programs
            .iter()
            .any(|program| matches!(
                crate::decode_static_operation(program),
                Ok(crate::StaticOperation::CantBeBlocked { .. })
            ))
    );
    assert_eq!(
        node.abilities[0].spec.targets[0].predicate,
        crate::oracle_node::bindings_tests::creature_with_power_at_most(2)
    );
    assert!(
        node.abilities[0]
            .spec
            .activation
            .as_ref()
            .unwrap()
            .taps_source
    );
}

#[test]
fn activated_regeneration_prohibition_compiles_without_card_identity_dispatch() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000321","name":"Any Jackal","layout":"normal","mana_cost":"{W}","type_line":"Creature — Jackal","oracle_text":"{W}: Target creature can't be regenerated this turn.","power":"1","toughness":"1","colors":["W"]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("regeneration prohibition");

    assert_eq!(
        compiled.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
    );
    assert_eq!(
        compiled.abilities[0]
            .spec
            .activation
            .as_ref()
            .unwrap()
            .mana_cost
            .as_ref()
            .unwrap()
            .symbols,
        [ManaSymbol::Kind(crate::ManaKind::White)]
    );
    assert_typed_regeneration_prohibition(&compiled.abilities[0]);
    crate::compiler_ice_tests::bone_shaman_activation_compiles_as_a_typed_rule_effect();
}

#[test]
fn activated_targeted_damage_compiles_from_reusable_primitives() {
    crate::compiler_activated::aura_attached_damage::tests::aura_activation_deals_damage_from_the_attached_creature();
    crate::compiler_damage_attached_source::tests::lowers_attached_damage_with_a_captured_live_source_query();
    crate::compiler_damage_source_power::tests::lowers_damage_equal_to_the_activating_creatures_power();
    crate::compiler_granted_ability::attached_subtype::tests::grants_activated_ability_while_enchanted_creature_has_subtype();
    let ruleset = default_ruleset().expect("ruleset");
    let cases = [
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000105","name":"Any Pinger","layout":"normal","type_line":"Creature — Wizard","oracle_text":"{T}: This creature deals 1 damage to any target.","power":"1","toughness":"1"}"#,
            1,
            None,
            0,
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000106","name":"Any Artillery","layout":"normal","type_line":"Creature — Orc","oracle_text":"{T}: This creature deals 2 damage to any target and 3 damage to you.","power":"1","toughness":"3"}"#,
            2,
            Some(3),
            0,
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000107","name":"Any Device","layout":"normal","type_line":"Artifact","oracle_text":"{3}, {T}: This artifact deals 1 damage to any target."}"#,
            1,
            None,
            1,
        ),
    ];
    for (source, amount, controller_amount, mana_symbols) in cases {
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("targeted activation");
        let activation = compiled.abilities[0]
            .spec
            .activation
            .as_ref()
            .expect("composed activated damage");
        assert!(activation.taps_source);
        assert_eq!(
            activation
                .mana_cost
                .as_ref()
                .expect("activated damage mana cost")
                .symbols
                .len(),
            mana_symbols
        );
        let operations = &compiled.abilities[0].program.operations;
        if let Some(controller_amount) = controller_amount {
            let simultaneous = operations
                .iter()
                .find_map(|op| match op {
                    vizier_rules::Operation::Simultaneous {
                        maximum: 2,
                        operations,
                    } => Some(operations),
                    _ => None,
                })
                .expect("simultaneous damage");
            for expected in [amount, controller_amount] {
                assert!(operations.iter().chain(simultaneous.iter()).any(|op| matches!(op, vizier_rules::Operation::ConstInt { value, .. } if *value == expected)));
            }
            assert_eq!(
                simultaneous
                    .iter()
                    .filter(|op| matches!(
                        op,
                        vizier_rules::Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::Damage,
                            ..
                        }
                    ))
                    .count(),
                2
            );
        } else {
            assert_eq!(
                crate::compiler_drk_capability_tests::steps(&compiled.abilities[0]),
                [
                    crate::compiler_drk_capability_tests::Step::Int(amount),
                    crate::compiler_drk_capability_tests::Step::Event(
                        vizier_rules::ProposalKind::Damage
                    ),
                ]
            );
        }
    }
    crate::compiler_ice_tests::karplusan_yeti_activation_compiles_as_power_exchange();

    crate::compiler_damage::assert_incinerate_compiles_to_damage_and_regeneration_prohibition();
}

#[test]
fn activated_controller_draw_compiles_from_reusable_primitives() {
    crate::class_draw_shape_tests::spell_draw_shapes_check_the_complete_program_and_controller();
    crate::compiler::spell_cantrip::surveil_tests::surveil_followed_by_draw_stays_in_one_ordered_spell();
    crate::compiler::spell_sequence::tests::targeted_spell_effect_and_draw_resolve_as_one_ability();
    crate::compiler::venture_render_tests::assert_reusable_counter_and_venture_roundtrips();
    crate::compiler::spell_sequence::tests::cantrip_artifact_and_rendered_source_preserve_programs(
    );
    crate::compiler_draw::tests::assert_counted_controller_draw_contract();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000108","name":"Any Tome","layout":"normal","type_line":"Artifact — Book","oracle_text":"{4}, {T}: Draw a card."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("controller draw activation");

    let activation = compiled.abilities[0]
        .spec
        .activation
        .as_ref()
        .expect("activation");
    assert!(activation.taps_source);
    assert_eq!(
        activation.mana_cost,
        Some(crate::ManaCostExpr {
            symbols: vec![crate::ManaSymbol::Generic(4)],
        })
    );
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&compiled.abilities[0]),
        [
            crate::compiler_drk_capability_tests::Step::Int(1),
            crate::compiler_drk_capability_tests::Step::Event(vizier_rules::ProposalKind::Draw),
        ]
    );
    assert!(matches!(
        compiled.abilities[0].program.parameters.as_slice(),
        [parameter] if parameter.value_type == vizier_rules::ValueType::Player
    ));
    assert!(
        !compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(operation, vizier_rules::Operation::ValidateTarget { .. })
            })
    );
}

include!("compiler_object_action_tests.rs");

#[test]
fn untap_restriction_and_source_untap_compile_without_card_identity() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000118","name":"Any Monolith","layout":"normal","type_line":"Artifact","oracle_text":"This artifact doesn't untap during your untap step.\n{T}: Add {C}{C}{C}.\n{3}: Untap this artifact."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("monolith abilities");

    assert_eq!(compiled.abilities.len(), 3);
    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[0].program),
        Ok(
            crate::StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: crate::UntapRestrictionSubject::Source,
            }
        )
    );
    assert!(
        compiled.abilities[0]
            .spec
            .referenced_permanent_types()
            .next()
            .is_none()
    );
    let mana = &compiled.abilities[1];
    assert!(mana.spec.activation.as_ref().unwrap().taps_source);
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(mana),
        [
            crate::compiler_drk_capability_tests::Step::Int(ManaColor::Colorless as i64),
            crate::compiler_drk_capability_tests::Step::Int(3),
            crate::compiler_drk_capability_tests::Step::Action(
                vizier_rules::ActionKind::AddResource
            ),
        ]
    );
    let untap = &compiled.abilities[2];
    let activation = untap.spec.activation.as_ref().unwrap();
    assert!(
        activation
            .mana_cost
            .as_ref()
            .is_some_and(|cost| cost.symbols == [ManaSymbol::Generic(3)])
    );
    assert!(!activation.taps_source);
    assert_eq!(activation.timing, crate::ActivationTiming::Any);
    assert_eq!(activation.tracking, crate::ActivationTracking::None);
    assert!(
        untap
            .program
            .operations
            .iter()
            .any(|op| matches!(op, vizier_rules::Operation::ConstBool { value: false, .. }))
    );
    assert!(untap.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::TapState,
            ..
        }
    )));

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000119","name":"Any Meekstone","layout":"normal","type_line":"Artifact","oracle_text":"Creatures with power 3 or greater don't untap during their controllers' untap steps."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("power-filtered untap restriction");
    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[0].program),
        Ok(
            crate::StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: crate::UntapRestrictionSubject::CreaturePowerAtLeast { minimum_power: 3 },
            }
        )
    );
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000120","name":"Any Magnetic Mountain","layout":"normal","type_line":"Enchantment","oracle_text":"Blue creatures don't untap during their controllers' untap steps."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("color-filtered untap restriction");
    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[0].program),
        Ok(
            crate::StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: crate::UntapRestrictionSubject::PermanentTypeAndColor {
                    permanent_type: PermanentType::Creature,
                    color: crate::ManaColor::Blue,
                },
            }
        )
    );
}

#[test]
fn mana_spend_as_permission_compiles_without_card_identity() {
    use vizier_rules::{Operation, RestrictionKind};

    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000120","name":"Any Lenses","layout":"normal","type_line":"Artifact","oracle_text":"You may spend white mana as though it were red mana."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("mana spend-as permission");

    assert_eq!(
        vizier_content_magic::decode_static_mana_permission(&compiled.abilities[0].program),
        Ok(vizier_content_magic::StaticManaPermission::SpendAs {
            actual: crate::ManaKind::White,
            allowed_as: crate::ManaKind::Red,
        })
    );
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            Operation::ConstInt { value: 0, .. },
            Operation::ConstInt { value: 3, .. },
            Operation::EmitRestriction {
                kind: RestrictionKind::ManaSpendAs,
                ..
            },
            Operation::Return,
        ]
    ));
}

#[test]
fn color_change_compiles_to_a_typed_color_operation() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000025","name":"Any Lace","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Target spell or permanent becomes blue."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("color change");

    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(op,
        vizier_rules::Operation::ConstInt { value, .. } if *value == ManaColor::Blue as i64))
    );
}

#[test]
fn chosen_x_draw_compiles_to_a_typed_integer_parameter() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000127","name":"Any Geyser","layout":"normal","mana_cost":"{X}{U}{U}","type_line":"Sorcery","oracle_text":"Target player draws X cards."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("chosen-X draw");
    assert!(matches!(
        compiled.abilities[0].program.parameters.as_slice(),
        [player, count]
            if player.value_type == vizier_rules::ValueType::Player
                && count.value_type == vizier_rules::ValueType::Int
    ));
    let [player, count] = compiled.abilities[0].program.parameters.as_slice() else {
        unreachable!()
    };
    assert!(compiled.abilities[0].program.operations.iter().any(|op| matches!(op, vizier_rules::Operation::ProposeEvent { kind: vizier_rules::ProposalKind::Draw, inputs } if inputs == &[*player, *count])));
}

#[test]
fn chosen_x_life_gain_compiles_to_a_typed_integer_parameter() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000128","name":"Any Stream","layout":"normal","mana_cost":"{X}{G}","type_line":"Sorcery","oracle_text":"Target player gains X life."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("chosen-X life gain");
    assert!(matches!(
        compiled.abilities[0].program.parameters.as_slice(),
        [player, amount]
            if player.value_type == vizier_rules::ValueType::Player
                && amount.value_type == vizier_rules::ValueType::Int
    ));
    let [player, amount] = compiled.abilities[0].program.parameters.as_slice() else {
        unreachable!()
    };
    assert!(compiled.abilities[0].program.operations.iter().any(|op| matches!(op, vizier_rules::Operation::ProposeEvent { kind: vizier_rules::ProposalKind::LifeChange, inputs } if inputs == &[*player, *amount])));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::LifeChange,
                        ..
                    }
                )
            })
    );
}

#[test]
fn chosen_x_pump_reuses_the_typed_integer_parameter() {
    crate::compiler_read_ahead_tests::domain_chapter_captures_the_controllers_count_and_roundtrips(
    );
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000129","name":"Any Howl","layout":"normal","mana_cost":"{X}{B}","type_line":"Instant","oracle_text":"Target creature gets +X/+0 until end of turn."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("chosen-X pump");
    assert!(matches!(
        compiled.abilities[0].program.parameters.as_slice(),
        [target, ability, amount]
            if target.value_type == vizier_rules::ValueType::Target
                && ability.value_type == vizier_rules::ValueType::Ability
                && amount.value_type == vizier_rules::ValueType::Int
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(op, vizier_rules::Operation::ConstInt { value: 0, .. }))
    );
    assert!(
        !compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );
}

#[test]
fn regeneration_spell_and_activation_share_one_typed_action() {
    let ruleset = default_ruleset().expect("ruleset");
    let cards = [
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000230","name":"Any Ward","layout":"normal","mana_cost":"{W}","type_line":"Instant","oracle_text":"Regenerate target creature.","keywords":["Regenerate"]}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000231","name":"Any Skeleton","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Skeleton","oracle_text":"{B}: Regenerate this creature. (The next time this creature would be destroyed this turn, instead tap it, remove it from combat, and heal all damage on it.)","power":"1","toughness":"1","keywords":["Heal","Regenerate"]}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000232","name":"Any Regeneration Aura","layout":"normal","mana_cost":"{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\n{G}: Regenerate enchanted creature.","keywords":["Enchant"]}"#,
        include_str!("../../../fixtures/cards/foundation-reknit.jsonl"),
    ];

    for card in cards {
        let compiled = crate::compile_oracle_fixture(card, &ruleset).expect("regeneration card");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| {
                ability.program.operations.iter().any(|op| {
                    matches!(
                        op,
                        vizier_rules::Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::RegenerateObject,
                            ..
                        }
                    )
                })
            })
            .expect("regeneration ability");
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::RegenerateObject,
                continuation_slot: None,
                ..
            }
        )));
    }
}

include!("compiler_aura_contract_tests.rs");

include!("compiler_modal_blast_tests.rs");

include!("compiler_integrated_contract_tests.rs");
