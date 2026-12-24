//! Assertions for activated-ability support that the accepted activation tests
//! run. They live beside `compiler_activated_tests`, which is at the file-size
//! limit.

use vizier_rules::{IntegerComparison, Operation, QueryKind};

use crate::{ActivationCondition, ActivationConditionValue, TargetSpecPredicate, default_ruleset};

/// Proves the declare-blockers window, the blocked-source condition and the
/// once-each-turn limit compose from one Oracle sentence.
#[test]
fn declare_blockers_blocked_source_limit_compiles() {
    crate::compiler_effects::granting_source_controller_sacrifice_draw::tests::granting_source_controller_is_read_before_the_grantor_is_sacrificed();
    crate::compiler_static::attached_combat_prohibition_granted_ability::tests::attached_combat_prohibition_composes_with_a_granted_activated_ability();
    crate::compiler_triggers::attached_object_return::tests::captured_zone_change_object_returns_to_the_source_controllers_battlefield();
    crate::compiler_triggers::attached_permanent_death_return::tests::attached_permanent_death_or_exile_returns_the_captured_object();
    crate::compiler_triggers::attached_permanent_death_return::tests::kaya_ghostform_compiles_creature_and_planeswalker_return_trigger();
    crate::compiler_triggers::enchanted_player_draw::tests::psychic_possession_compiles_all_three_oracle_abilities();
    crate::ability_references::related_object_filters::tests::exposes_excluded_related_object_subtypes_to_the_catalog();
    crate::compiler_activated::power_target_damage::tests::compiles_and_renders_the_granted_combat_damage_ability();
    crate::compiler_destroy_related_blockers::tests::compiles_the_complete_coils_of_the_medusa_oracle_card();
    crate::compiler_prevention::attached_redirection::tests::ward_of_piety_redirects_attached_damage_to_any_target();
    crate::compiler_prevention::chosen_source_target::tests::charm_peddler_prevents_damage_from_a_chosen_source();
    crate::compiler_activated_power_up_tests::assert_power_up_compiles_composed_effects_renders_and_round_trips();
    crate::compiler_activated_power_up_tests::assert_power_up_requires_its_printed_prefix();
    crate::compiler_activated_source_return_assertions::assert_source_return_discard_cost();
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000179","name":"Generic Blocked Brawler","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Wolverine","oracle_text":"{R}: This creature gets +2/+0 until end of turn. Activate only during the declare blockers step, only if at least one creature is blocking this creature, and only once each turn.","power":"2","toughness":"2"}"#;
    let rules = default_ruleset().expect("ruleset");
    let card = crate::compiler::compile_oracle_fixture(source, &rules).expect("activation");
    let activation = card.abilities[0].spec.activation.as_ref().unwrap();
    assert_eq!(
        activation.timing,
        crate::ActivationTiming::during_step(crate::TriggerStep::DeclareBlockers, false)
    );
    assert_eq!(activation.tracking, crate::ActivationTracking::OnceEachTurn);
    assert_eq!(
        activation.conditions,
        vec![ActivationCondition {
            value: ActivationConditionValue::SourceIsBlocked,
            comparison: IntegerComparison::GreaterThanOrEqual,
            operand: 1,
        }]
    );
}

/// Proves an exact power and toughness restricts a target, and that an
/// unparsed restriction does not fall back to any creature.
#[test]
fn exact_power_toughness_target_compiles() {
    fn contains(
        predicate: &vizier_rules::ObjectPredicate,
        expected: &vizier_rules::ObjectPredicate,
    ) -> bool {
        predicate == expected
            || predicate
                .children()
                .iter()
                .any(|child| contains(child, expected))
    }
    let card = crate::compiler::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000180","name":"Generic Meek Aegis","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{1}, {T}: Target 1/1 creature gets +1/+2 until end of turn."}"#,
        &default_ruleset().expect("ruleset"),
    )
    .expect("exact power toughness target");
    let TargetSpecPredicate::ObjectMatching { predicate, .. } =
        &card.abilities[0].spec.targets[0].predicate
    else {
        panic!("exact power and toughness target must use an object predicate");
    };
    for number in [
        vizier_rules::ObjectNumber::Power,
        vizier_rules::ObjectNumber::Toughness,
    ] {
        assert!(contains(
            predicate,
            &vizier_rules::ObjectPredicate::Compare {
                number,
                comparison: IntegerComparison::Equal,
                value: 1,
            }
        ));
    }
    assert!(contains(
        predicate,
        &vizier_rules::ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit())
    ));
    assert!(
        crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000182","name":"Generic Odd Aegis","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{1}, {T}: Target 1/1/1 creature gets +1/+2 until end of turn."}"#,
            &default_ruleset().expect("ruleset"),
        )
        .is_err()
    );
}

/// Proves an activation that notes its paid mana kind, and the paired mana
/// ability that spends a charge counter to add that kind, and additional tap
/// payments for any-color mana without introducing targets.
#[test]
fn noted_mana_kind_activations_compile() {
    exhaust_contracts::compiles_citanul_tap_cost_for_an_artifact_or_creature();
    for subject in ["creature", "permanent"] {
        let text =
            format!("{{T}}, Tap an untapped {subject} you control: Add one mana of any color.");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000185",
            "name": "Generic Cooperation Mana Source", "layout": "normal",
            "type_line": "Artifact", "oracle_text": text,
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
            .expect("additional tap mana clause");
        let ability = &card.abilities[0];
        let activation = ability.spec.activation.as_ref().unwrap();
        assert!(activation.mana_ability && activation.taps_source);
        assert!(ability.spec.targets.is_empty());
        let additional_costs = &ability.spec.additional_costs;
        let [crate::AdditionalCostSpec::Exhaust(predicate)] = additional_costs.as_slice() else {
            panic!("tap payment must remain an exhaust cost");
        };
        assert!(matches!(predicate,
            TargetSpecPredicate::PermanentCharacteristics { required_types, controller, .. }
            if *controller == crate::TargetSpecControllerRelation::SourceController
                && required_types == &if subject == "creature" {
                    vec![crate::PermanentType::Creature]
                } else { Vec::new() }
        ));
    }
    crate::compiler_mana::chosen_color_choice::tests::fixed_or_chosen_color_compiles_costs_colors_and_round_trips();
    crate::compiler_mana::chosen_color_choice::tests::fixed_or_chosen_color_refuses_other_amounts_references_and_trailing_text();
    crate::compiler_mana::chosen_color::tests::chosen_color_mana_compiles_costs_and_renders_from_typed_ir();
    let card = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000181","name":"Generic Noting Amulet","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{1}, {T}: Put a charge counter on this artifact. Note the type of mana spent to pay this activation cost. Activate only if there are no charge counters on this artifact.\n{T}, Remove a charge counter from this artifact: Add one mana of this artifact's last noted type."}"#,
        &default_ruleset().expect("ruleset"),
    )
    .expect("noted mana kind activations");
    assert_eq!(card.abilities.len(), 2);
    let activation = card.abilities[0]
        .spec
        .activation
        .as_ref()
        .expect("charge activation");
    assert_eq!(activation.notes_mana_kind_slot, Some(0));
    assert!(!activation.mana_ability);
    assert_eq!(
        activation.conditions,
        vec![ActivationCondition {
            value: ActivationConditionValue::SourceCounterCount(crate::CounterKind::Charge),
            comparison: IntegerComparison::Equal,
            operand: 0,
        }]
    );
    assert!(
        card.abilities[0]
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
    let activation = card.abilities[1]
        .spec
        .activation
        .as_ref()
        .expect("mana activation");
    assert!(activation.mana_ability);
    assert_eq!(activation.notes_mana_kind_slot, None);
    assert_eq!(
        activation.source_counter_cost,
        Some(crate::SourceCounterCostSpec {
            counter: crate::CounterKind::Charge,
            count: 1,
        })
    );
    let operations = &card.abilities[1].program.operations;
    let query = operations
        .iter()
        .find_map(|operation| {
            if let Operation::Query {
                kind: QueryKind::ObjectStoredInteger,
                inputs,
                ..
            } = operation
            {
                Some(inputs.as_slice())
            } else {
                None
            }
        })
        .expect("stored-integer read");
    let [source, slot, default] = query else {
        panic!("object, slot and default operands")
    };
    assert_eq!(*source, card.abilities[1].program.parameters[1]);
    assert!(operations.contains(&Operation::ConstInt {
        out: *slot,
        value: 0
    }));
    assert!(operations.contains(&Operation::ConstInt {
        out: *default,
        value: -1
    }));
    // Noting requires a mana cost to note.
    assert!(
        crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000183","name":"Generic Costless Amulet","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Put a charge counter on this artifact. Note the type of mana spent to pay this activation cost."}"#,
            &default_ruleset().expect("ruleset"),
        )
        .is_err()
    );
    // Two mana may be two types, and neither is "the type of mana spent".
    assert!(
        crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000184","name":"Generic Costly Amulet","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{2}, {T}: Put a charge counter on this artifact. Note the type of mana spent to pay this activation cost."}"#,
            &default_ruleset().expect("ruleset"),
        )
        .is_err()
    );
}

/// Subtype-limited pumps keep the creature requirement and allow either
/// controller's matching creature, including the source itself.
pub(crate) fn assert_subtype_target_pump() {
    let card = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000185","name":"Generic Subtype Tuner","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature — Assembly-Worker","oracle_text":"{T}: Target Assembly-Worker creature gets +1/+1 until end of turn.","power":"2","toughness":"2"}"#,
        &default_ruleset().expect("ruleset"),
    )
    .expect("subtype-targeted pump");
    // Node lowering: the target reads the registered creature type.
    let ability = &card.abilities[0];
    assert!(ability.spec.activation.as_ref().unwrap().taps_source);
    let target = &ability.spec.targets[0];
    assert_eq!((target.minimum, target.maximum), (1, 1));
    assert_eq!(
        target.predicate,
        TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::All(vec![
                vizier_rules::ObjectPredicate::Subtype(0),
                vizier_rules::ObjectPredicate::CardTypes(
                    crate::PermanentType::Creature.runtime_bit()
                ),
            ]),
            inputs: vec![crate::TargetSpecPredicateInput::Subtype(
                "Assembly-Worker".to_owned()
            )],
        }
    );
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(ability),
        [
            crate::compiler_drk_capability_tests::Step::Int(1),
            crate::compiler_drk_capability_tests::Step::Int(1),
            crate::compiler_drk_capability_tests::Step::Action(
                vizier_rules::ActionKind::CreateContinuousEffect
            ),
        ]
    );
}

#[path = "compiler_activated_cost_exhaust_tests.rs"]
mod exhaust_contracts;
