use crate::{
    ActivationSourceDisposition, ActivationTiming, ActivationTracking, BasicLandType,
    CoverageStatus, GrantedKeyword, ManaColor, NumberExpr, NumberVariable, PermanentSelector,
    PermanentType, ReminderPolicy, RulesTextRenderer, TargetSpecComparison,
    TargetSpecNumericComparison, TargetSpecNumericValue, TargetSpecObjectRole, TargetSpecPredicate,
    audit_oracle_fixtures, compile_json_line, default_ruleset, ruleset_for_cards,
};

fn sorcery_timed_sacrifice_destruction_lowers_and_round_trips() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000917","name":"Generic Sorcery Hunter","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Human Knight","oracle_text":"Sacrifice this creature: Destroy target artifact or enchantment. Activate only as a sorcery.","power":"3","toughness":"1"}"#;
    let card = compile_json_line(source, &default_ruleset().expect("ruleset"))
        .expect("sorcery-timed sacrifice destruction");
    assert_eq!(card.coverage.status, CoverageStatus::Parsed);
    let ability = &card.abilities[0];
    let activation = ability.spec.activation.as_ref().expect("activation");
    assert_eq!(activation.timing, ActivationTiming::Sorcery);
    assert_eq!(activation.tracking, ActivationTracking::None);
    assert_eq!(
        activation.source_disposition,
        ActivationSourceDisposition::Sacrifice
    );
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(ability),
        [
            crate::compiler_drk_capability_tests::Step::Bool(true),
            crate::compiler_drk_capability_tests::Step::Action(
                vizier_rules::ActionKind::DestroyObject
            ),
        ]
    );
    assert!(
        !ability
            .program
            .operations
            .iter()
            .any(|operation| { matches!(operation, vizier_rules::Operation::NativeCall { .. }) })
    );
    assert_eq!(
        canonical_rules_text(source),
        "Sacrifice this creature: Destroy target artifact or enchantment. Activate only as a sorcery."
    );
}

type TargetPredicateMatcher = fn(&TargetSpecPredicate) -> bool;

fn activated_destroy_target_restrictions_lower_to_typed_predicates() {
    let ruleset = default_ruleset().expect("ruleset");
    let cases: &[(&str, &str, TargetPredicateMatcher)] = &[
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000090b","name":"Typed Land Aura Hunter","layout":"normal","mana_cost":"{G}{G}","type_line":"Creature — Elf","oracle_text":"{G}{G}, {T}: Destroy target Aura attached to a land.","power":"1","toughness":"1"}"#,
            "{G}{G}, {T}: Destroy target Aura attached to a land.",
            |predicate: &TargetSpecPredicate| {
                matches!(
                    predicate,
                    TargetSpecPredicate::PermanentAttachedToTypes {
                        required_subtypes,
                        attached_to_types,
                    } if required_subtypes == &["Aura"]
                        && attached_to_types == &[PermanentType::Land]
                )
            },
        ),
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000090c","name":"Typed Black Hunter","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Human Cleric","oracle_text":"{1}{W}, {T}: Destroy target black creature.","power":"1","toughness":"1"}"#,
            "{1}{W}, {T}: Destroy target black creature.",
            |predicate: &TargetSpecPredicate| {
                *predicate
                    == TargetSpecPredicate::ObjectMatching {
                        domain: vizier_content_magic::TargetObjectDomain::Permanent,
                        predicate: vizier_rules::ObjectPredicate::All(vec![
                            vizier_rules::ObjectPredicate::Colors(ManaColor::Black.runtime_bit()),
                            vizier_rules::ObjectPredicate::CardTypes(
                                PermanentType::Creature.runtime_bit(),
                            ),
                        ]),
                        inputs: vec![],
                    }
            },
        ),
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000090d","name":"Typed Creature Aura Hunter","layout":"normal","mana_cost":"{W}","type_line":"Creature — Human Cleric","oracle_text":"{T}: Destroy target Aura attached to a creature you control.","power":"1","toughness":"1"}"#,
            "{T}: Destroy target Aura attached to a creature you control.",
            |predicate: &TargetSpecPredicate| {
                matches!(
                    predicate,
                    TargetSpecPredicate::PermanentAttachedToTypesByController {
                        required_subtypes,
                        attached_to_types,
                        controller,
                    } if required_subtypes == &["Aura"]
                        && attached_to_types == &[PermanentType::Creature]
                        && *controller
                            == crate::TargetSpecControllerRelation::SourceController
                )
            },
        ),
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000090e","name":"Typed Islandwalk Hunter","layout":"normal","mana_cost":"{U}{U}","type_line":"Creature — Merfolk Assassin","oracle_text":"{T}: Destroy target creature with islandwalk.","power":"1","toughness":"2"}"#,
            "{T}: Destroy target creature with islandwalk.",
            |predicate: &TargetSpecPredicate| {
                *predicate
                    == TargetSpecPredicate::ObjectMatching {
                        domain: vizier_content_magic::TargetObjectDomain::Permanent,
                        predicate: vizier_rules::ObjectPredicate::All(vec![
                            vizier_rules::ObjectPredicate::CardTypes(
                                PermanentType::Creature.runtime_bit(),
                            ),
                            vizier_rules::ObjectPredicate::Keyword(
                                GrantedKeyword::Islandwalk.runtime_tag(),
                            ),
                        ]),
                        inputs: vec![],
                    }
            },
        ),
    ];
    for (source, oracle_text, predicate_matches) in cases {
        let card = compile_json_line(source, &ruleset).expect("activated destruction source");
        assert_eq!(card.coverage.status, CoverageStatus::Parsed);
        assert!(
            predicate_matches(&card.abilities[0].spec.targets[0].predicate),
            "{oracle_text}: {:?}",
            card.abilities[0].spec.targets[0].predicate
        );
        assert_eq!(
            crate::compiler_drk_capability_tests::steps(&card.abilities[0]),
            [
                crate::compiler_drk_capability_tests::Step::Bool(true),
                crate::compiler_drk_capability_tests::Step::Action(
                    vizier_rules::ActionKind::DestroyObject
                ),
            ]
        );
        assert!(
            !card.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
        assert_eq!(canonical_rules_text(source), *oracle_text);
    }
}

fn source(name: &str, oracle_id: &str) -> String {
    format!(
        r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{X}}{{R}}","type_line":"Sorcery","oracle_text":"Destroy target artifact with mana value X. It can't be regenerated. {name} deals X damage to that artifact's controller."}}"#
    )
}

#[test]
fn numeric_permanent_destruction_is_composed_without_card_identity() {
    use crate::compiler_power_destroy_riders::tests as riders;
    super::tapped_tests::tapped_destruction_compiles_lowers_renders_and_roundtrips();
    super::creature_or_planeswalker_tests::union_destruction_compiles_lowers_and_roundtrips();
    super::creature_or_planeswalker_tests::union_destruction_composes_with_convoke_and_surveil();
    riders::power_destroy_then_investigate_is_one_spell_resolution();
    riders::power_destroy_then_scry_resolves_destroy_before_the_library_choice();
    riders::assigned_split_line_oracle_text_compiles_as_one_spell();
    riders::nonregenerating_riders_render_the_restriction();
    super::creature_tests::creature_destruction_lowers_and_renders_without_card_identity();
    super::power::power_bounds_compile_render_and_round_trip();
    sorcery_timed_sacrifice_destruction_lowers_and_round_trips();
    let ruleset = default_ruleset().expect("ruleset");
    for (name, oracle_id) in [
        ("Generic Detonation", "00000000-0000-4000-8000-000000000901"),
        ("Calculated Shatter", "00000000-0000-4000-8000-000000000902"),
    ] {
        let json = source(name, oracle_id);
        let compiled = compile_json_line(&json, &ruleset).expect("numeric permanent destruction");
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|op| matches!(
                    op,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::DestroyObject,
                        ..
                    }
                ))
        );
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
        let ability = &compiled.abilities[0];
        assert!(matches!(
            &ability.spec.targets[0].predicate,
            TargetSpecPredicate::ObjectNumericComparison(TargetSpecNumericComparison {
                role: TargetSpecObjectRole::Permanent,
                required_types,
                value: TargetSpecNumericValue::ManaValue,
                comparison: TargetSpecComparison::Equal,
                operand: NumberExpr::Variable(NumberVariable::ChosenX),
            }) if required_types == &[PermanentType::Artifact]
        ));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::TargetController,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage,
                ..
            }
        )));
        assert!(
            !ability
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
    }
    assert_subtype_destruction_mana_value_damage_is_generic();
    assert_mass_land_destruction_payment_carries_parsed_amounts();
    ice_destruction_spells_compile_from_oracle_text();
    nonblack_target_destruction_excludes_only_the_named_color();
    three_card_type_mass_destruction_selects_every_named_type();
    activated_destroy_target_restrictions_lower_to_typed_predicates();

    let program = crate::compiler_effects::announced_target_destruction(3, true);
    assert!(matches!(
        program.operations.as_slice(),
        [
            vizier_rules::Operation::Select {
                selector: vizier_rules::SelectorKind::LegalTargets,
                maximum: 3,
                ..
            },
            vizier_rules::Operation::Select {
                selector: vizier_rules::SelectorKind::ObjectsFromTargets,
                maximum: 3,
                ..
            },
            vizier_rules::Operation::ConstBool { value: true, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DestroyObjects,
                item_bound: 3,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));
}

#[test]
fn numeric_permanent_destruction_preserves_changed_relationships() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = source("Generic Detonation", "00000000-0000-4000-8000-000000000903");
    let bounded = source.replace("mana value X", "mana value X or less");
    let owner = source.replace("that artifact's controller", "that artifact's owner");
    let other = source.replace("Generic Detonation deals", "Another Source deals");
    let card = compile_json_line(&bounded, &ruleset).expect("X is an upper bound");
    assert!(matches!(
        &card.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::ObjectNumericComparison(TargetSpecNumericComparison {
            comparison: TargetSpecComparison::LessThanOrEqual,
            operand: NumberExpr::Variable(NumberVariable::ChosenX),
            ..
        })
    ));
    let card = compile_json_line(&owner, &ruleset).expect("owner of targeted artifact");
    let ops = &card.abilities[0].program.operations;
    assert!(ops.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::Query {
            kind: vizier_rules::QueryKind::Owner,
            ..
        }
    )));
    assert!(!ops.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::Query {
            kind: vizier_rules::QueryKind::TargetController,
            ..
        }
    )));
    assert_eq!(
        audit_oracle_fixtures(&other, &ruleset).cards[0].status,
        CoverageStatus::Unsupported
    );
}

#[test]
fn numeric_permanent_destruction_renders_from_typed_parts() {
    let base = default_ruleset().expect("ruleset");
    let compiled = compile_json_line(
        &source("Generic Detonation", "00000000-0000-4000-8000-000000000904"),
        &base,
    )
    .expect("numeric permanent destruction");
    let ruleset =
        ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &ruleset).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("canonical rules text"),
        "Destroy target artifact with mana value X. It can't be regenerated. Generic Detonation deals X damage to that artifact's controller."
    );
    assert_linked_damage_and_land_payment_destruction_render_from_typed_parts();
    nonblack_target_destruction_renders_from_typed_parts();
    three_card_type_mass_destruction_renders_from_typed_parts();
    let unrestricted = r#"{"oracle_id":"00000000-0000-4000-8000-000000000917","name":"Generic Demolition Device","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{7}, {T}, Sacrifice this artifact: Destroy target permanent."}"#;
    let compiled = compile_json_line(unrestricted, &base).expect("unrestricted destruction");
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::Permanent
    ));
    assert_eq!(
        canonical_rules_text(unrestricted),
        "{7}, {T}, Sacrifice this artifact: Destroy target permanent."
    );
    unrestricted_destruction_uses_permanent_predicate_and_roundtrips();
}

fn canonical_rules_text(source: &str) -> String {
    let base = default_ruleset().expect("ruleset");
    let compiled = compile_json_line(source, &base).expect("compiled card");
    assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
    let ruleset =
        ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &ruleset).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    report.plain_text(&catalog).expect("canonical rules text")
}

fn unrestricted_destruction_uses_permanent_predicate_and_roundtrips() {
    let base = default_ruleset().expect("ruleset");
    for (type_line, oracle_text) in [
        ("Instant", "Destroy target permanent."),
        (
            "Instant",
            "Destroy target permanent. It can't be regenerated.",
        ),
        ("Artifact", "{T}: Destroy target permanent."),
        (
            "Artifact",
            "{7}, {T}, Sacrifice this artifact: Destroy target permanent.",
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-000000000918","name":"Generic Unrestricted Destruction","layout":"normal","mana_cost":"{{3}}","type_line":"{type_line}","oracle_text":"{oracle_text}"}}"#
        );
        let compiled = compile_json_line(&source, &base).expect("unrestricted destruction");
        assert_eq!(
            compiled.abilities[0].spec.targets[0].predicate,
            TargetSpecPredicate::Permanent
        );
        let ruleset =
            ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &ruleset).expect("catalog");
        assert_eq!(
            catalog.abilities[0].targets[0].predicate,
            vizier_content_magic::TargetPredicate::Permanent
        );
        assert_eq!(canonical_rules_text(&source), oracle_text);
    }
    // The explicitly enumerated union excludes planeswalkers.
    let union = r#"{"oracle_id":"00000000-0000-4000-8000-000000000919","name":"Generic Four Type Destruction","layout":"normal","type_line":"Instant","oracle_text":"Destroy target artifact, creature, enchantment, or land."}"#;
    let compiled = crate::compile_oracle_fixture(union, &base).expect("typed four-type removal");
    assert_eq!(
        compiled.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Artifact,
            PermanentType::Creature,
            PermanentType::Enchantment,
            PermanentType::Land,
        ])
    );
}

const NONBLACK_DESTRUCTION: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000915","name":"Any Banishing","layout":"normal","mana_cost":"{2}{B}","type_line":"Instant","oracle_text":"Destroy target nonblack creature. It can't be regenerated."}"#;

const THREE_TYPE_DESTRUCTION: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000916","name":"Any Jokulhaups","layout":"normal","mana_cost":"{4}{R}{R}","type_line":"Sorcery","oracle_text":"Destroy all artifacts, creatures, and lands. They can't be regenerated."}"#;

fn nonblack_target_destruction_excludes_only_the_named_color() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_json_line(NONBLACK_DESTRUCTION, &ruleset).expect("nonblack destruction");
    let ability = &compiled.abilities[0];
    assert_eq!(
        ability.spec.targets[0].predicate,
        TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::All(vec![
                vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                vizier_rules::ObjectPredicate::Not(Box::new(
                    vizier_rules::ObjectPredicate::Colors(crate::ManaColor::Black.runtime_bit()),
                )),
            ]),
            inputs: Vec::new(),
        }
    );
}

fn nonblack_target_destruction_renders_from_typed_parts() {
    assert_eq!(
        canonical_rules_text(NONBLACK_DESTRUCTION),
        "Destroy target nonblack creature. It can't be regenerated."
    );
}

fn three_card_type_mass_destruction_selects_every_named_type() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled =
        compile_json_line(THREE_TYPE_DESTRUCTION, &ruleset).expect("three-type destruction");
    let operations = &compiled.abilities[0].program.operations;
    let mask = PermanentType::Artifact.runtime_bit()
        | PermanentType::Creature.runtime_bit()
        | PermanentType::Land.runtime_bit();
    assert!(operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::SelectMatching {
            predicate: vizier_rules::ObjectPredicate::CardTypes(types), ..
        } if *types == mask)));
    assert!(operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::DestroyObjects,
            ..
        }
    )));
}

fn three_card_type_mass_destruction_renders_from_typed_parts() {
    assert_eq!(
        canonical_rules_text(THREE_TYPE_DESTRUCTION),
        "Destroy all artifacts, creatures, and lands. They can't be regenerated."
    );
}

fn assert_subtype_destruction_mana_value_damage_is_generic() {
    let ruleset = default_ruleset().expect("ruleset");
    let name = "Typed Wall Blast";
    let oracle_id = "00000000-0000-4000-8000-000000000905";
    let subtype = "Wall";
    let line = format!(
        r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{1}}{{R}}","type_line":"Instant","oracle_text":"Destroy target {subtype}. It can't be regenerated. {name} deals damage equal to that {subtype}'s mana value to the {subtype}'s controller."}}"#
    );
    let card = crate::compiler::compile_oracle_fixture(&line, &ruleset)
        .expect("subtype destruction damage");
    assert!(matches!(
        &card.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::Subtype(0),
            inputs,
        } if inputs == &[crate::TargetSpecPredicateInput::Subtype(subtype.to_owned())]
    ));
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::Query {
                    kind: vizier_rules::QueryKind::TargetManaValue,
                    ..
                }
            ))
    );
}

fn assert_mass_land_destruction_payment_carries_parsed_amounts() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000909","name":"Typed Flashfires","layout":"normal","mana_cost":"{3}{R}","type_line":"Sorcery","oracle_text":"Destroy all Plains."}"#;
    let current = crate::compile_oracle_fixture(source, &ruleset).unwrap();
    let node = &current.abilities[0];
    assert!(node.display.is_some());
    let operations = &node.program.operations;
    assert!(node.spec.targets.is_empty());
    assert!(operations.iter().any(
        |op| matches!(op, vizier_rules::Operation::ConstSubtype { value, .. } if value == "Plains")
    ));
    assert!(operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::DestroyObjects,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&current))
        .expect("basic land destruction ruleset");
    let catalog =
        crate::build_catalog(vec![current], &linked).expect("basic land destruction catalog");
    assert_eq!(
        RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("basic land destruction rules text"),
        "Destroy all Plains."
    );
    for (name, oracle_id, land_word, land_type) in [
        (
            "Typed Plains Ruin",
            "00000000-0000-4000-8000-000000000906",
            "Plains",
            BasicLandType::Plains,
        ),
        (
            "Typed Swamp Ruin",
            "00000000-0000-4000-8000-000000000908",
            "Swamps",
            BasicLandType::Swamp,
        ),
    ] {
        let line = mass_land_payment_source(name, oracle_id, land_word, "1", 2);
        let card = compile_json_line(&line, &ruleset).expect("mass land destruction payment");
        let operations = &card.abilities[0].program.operations;
        let (selector, mask) = crate::compiler_effects::permanent_selector_ir(
            &PermanentSelector::BasicLandTypes(vec![land_type]),
        );
        assert!(operations.iter().any(|operation| matches!(operation,
            vizier_rules::Operation::Select { selector: actual, inputs, .. }
                if *actual == selector && operations.iter().any(|op| matches!(op,
                    vizier_rules::Operation::ConstInt { out, value } if *out == inputs[1] && *value == mask))
        )));
        assert!(
            card.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::PayOrTakeDamageForDestroyedObjects,
                            continuation_slot: Some(0),
                            ..
                        }
                    )
                })
        );
    }
    // The damage and payment are operands of the typed action, so every
    // printed amount resolves as itself rather than as one lowered pair.
    for (damage, payment) in [("2", 2_u32), ("1", 3)] {
        let line = mass_land_payment_source(
            "Typed Swamp Ruin",
            "00000000-0000-4000-8000-000000000909",
            "Swamps",
            damage,
            payment,
        );
        let card = compile_json_line(&line, &ruleset).expect("other printed amounts");
        let expected_damage = damage.parse::<u16>().expect("damage");
        let operations = &card.abilities[0].program.operations;
        let Some(vizier_rules::Operation::ApplyAction { inputs, .. }) =
            operations.iter().find(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::PayOrTakeDamageForDestroyedObjects,
                        ..
                    }
                )
            })
        else {
            panic!("typed destruction payment action");
        };
        let constant = |register: vizier_rules::Register| {
            operations.iter().find_map(|operation| {
                if let vizier_rules::Operation::ConstInt { out, value } = operation
                    && *out == register
                {
                    Some(*value)
                } else {
                    None
                }
            })
        };
        assert_eq!(constant(inputs[2]), Some(i64::from(expected_damage)));
        assert_eq!(constant(inputs[3]), Some(i64::from(payment)));
    }
}

fn mass_land_payment_source(
    name: &str,
    oracle_id: &str,
    land_word: &str,
    damage: &str,
    payment: u32,
) -> String {
    format!(
        r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{2}}{{B}}{{B}}","type_line":"Sorcery","oracle_text":"Destroy all {land_word}. For each land destroyed this way, {name} deals {damage} damage to that land's controller unless they pay {{{payment}}}."}}"#
    )
}

fn assert_linked_damage_and_land_payment_destruction_render_from_typed_parts() {
    for (line, text) in [
        (
            r#"{"oracle_id":"daa90a75-c600-41bd-9311-ec21cf51480b","name":"Detonate","layout":"normal","mana_cost":"{X}{R}","type_line":"Sorcery","oracle_text":"Destroy target artifact with mana value X. It can't be regenerated. Detonate deals X damage to that artifact's controller."}"#,
            "Destroy target artifact with mana value X. It can't be regenerated. Detonate deals X damage to that artifact's controller.",
        ),
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000090a","name":"Typed Swamp Ruin","layout":"normal","mana_cost":"{2}{B}{B}","type_line":"Sorcery","oracle_text":"Destroy all Swamps. For each land destroyed this way, Typed Swamp Ruin deals 1 damage to that land's controller unless they pay {2}."}"#,
            "Destroy all Swamps. For each land destroyed this way, Typed Swamp Ruin deals 1 damage to that land's controller unless they pay {2}.",
        ),
    ] {
        let base = default_ruleset().expect("ruleset");
        let compiled = compile_json_line(line, &base).expect("compiled card");
        let ruleset =
            ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &ruleset).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("canonical rules text"),
            text
        );
    }
}

fn ice_destruction_spells_compile_from_oracle_text() {
    let ruleset = default_ruleset().expect("ruleset");
    for (name, oracle_id, type_line, oracle_text) in [
        (
            "Venomous Breath",
            "fc73bd1b-c713-4825-9f2d-f6ae95dddf09",
            "Instant",
            "Choose target creature. At this turn's next end of combat, destroy all creatures that blocked or were blocked by it this turn.",
        ),
        (
            "Essence Vortex",
            "ea38a211-a7b0-49fe-b5dc-7eca7610cccb",
            "Instant",
            "Destroy target creature unless its controller pays life equal to its toughness. A creature destroyed this way can't be regenerated.",
        ),
        (
            "Fumarole",
            "a9e33138-e1c0-4b69-b868-1ce8493c073d",
            "Sorcery",
            "As an additional cost to cast this spell, pay 3 life.\nDestroy target creature and target land.",
        ),
        (
            "Anarchy",
            "b91ed762-9232-4b77-abf4-97f66637f49c",
            "Sorcery",
            "Destroy all white permanents.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": oracle_id,
            "name": name,
            "layout": "normal",
            "mana_cost": "{1}{R}",
            "type_line": type_line,
            "oracle_text": oracle_text,
        })
        .to_string();
        let compiled = compile_json_line(&source, &ruleset)
            .unwrap_or_else(|coverage| panic!("{name} coverage: {coverage:?}"));
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed, "{name}");
        // The typed IR is the only card record, so it has to render the exact
        // printed clause back.
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .unwrap_or_else(|error| panic!("{name} linked ruleset: {error:?}"));
        let catalog = crate::build_catalog(vec![compiled], &linked)
            .unwrap_or_else(|error| panic!("{name} catalog: {error:?}"));
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{name}: {:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("canonical rules text"),
            oracle_text,
            "{name}"
        );
    }
}
