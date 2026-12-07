//! Assertions for activated-ability support that the accepted activation tests
//! run. They live beside `compiler_activated_tests`, which is at the file-size
//! limit.

use vizier_rules::{IntegerComparison, Operation, QueryKind};

use crate::{
    AbilityAst, ActivationCondition, ActivationConditionValue, ActivationTiming,
    ActivationTracking, EffectSpec, NumberExpr, TargetSpecPredicate, TriggerStep,
    compile_json_line, default_ruleset,
};

/// Proves the declare-blockers window, the blocked-source condition and the
/// once-each-turn limit compose from one Oracle sentence.
#[test]
fn declare_blockers_blocked_source_limit_compiles() {
    crate::compiler_effects::granting_source_controller_sacrifice_draw::tests::granting_source_controller_is_read_before_the_grantor_is_sacrificed();
    crate::compiler_static::attached_combat_prohibition_granted_ability::tests::attached_combat_prohibition_composes_with_a_granted_activated_ability();
    crate::compiler_triggers::attached_object_return::tests::captured_zone_change_object_returns_to_the_source_controllers_battlefield();
    crate::compiler_triggers::attached_permanent_death_return::tests::attached_permanent_death_or_exile_returns_the_captured_object();
    crate::compiler_triggers::attached_permanent_death_return::tests::kaya_ghostform_compiles_creature_and_planeswalker_return_trigger();
    crate::compiler_triggers::enchanted_player_draw::tests::enchanted_opponent_draw_trigger_is_typed_and_optional_for_its_controller();
    crate::compiler_triggers::enchanted_player_draw::tests::psychic_possession_compiles_all_three_oracle_abilities();
    crate::ability_references::related_object_filters::tests::exposes_excluded_related_object_subtypes_to_the_catalog();
    crate::compiler_activated::power_target_damage::tests::compiles_and_renders_the_granted_combat_damage_ability();
    crate::compiler_damage::power_target::tests::lowers_source_power_damage_to_combat_target_as_a_damage_proposal();
    crate::compiler_destroy_related_blockers::tests::compiles_the_complete_coils_of_the_medusa_oracle_card();
    crate::compiler_prevention::attached_redirection::tests::ward_of_piety_redirects_attached_damage_to_any_target();
    crate::compiler_prevention::chosen_source_target::tests::charm_peddler_prevents_damage_from_a_chosen_source();
    crate::compiler_activated_power_up_tests::assert_power_up_compiles_composed_effects_renders_and_round_trips();
    crate::compiler_activated_power_up_tests::assert_power_up_requires_its_printed_prefix();
    crate::compiler_activated_source_return_assertions::assert_source_return_discard_cost();
    let card = compile_json_line(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000179","name":"Generic Blocked Brawler","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Wolverine","oracle_text":"{R}: This creature gets +2/+0 until end of turn. Activate only during the declare blockers step, only if at least one creature is blocking this creature, and only once each turn.","power":"2","toughness":"2"}"#,
        &default_ruleset().expect("ruleset"),
    )
    .expect("declare blockers activation");
    let AbilityAst::ActivatedEffects {
        activation,
        effects,
        ..
    } = &card.abilities[0].ast
    else {
        panic!("activated ability");
    };
    assert_eq!(
        activation.timing,
        ActivationTiming::during_step(TriggerStep::DeclareBlockers, false)
    );
    assert_eq!(activation.tracking, ActivationTracking::OnceEachTurn);
    assert_eq!(
        activation.conditions,
        vec![ActivationCondition {
            value: ActivationConditionValue::SourceIsBlocked,
            comparison: IntegerComparison::GreaterThanOrEqual,
            operand: 1,
        }]
    );
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::Pump {
            power: NumberExpr::Constant(2),
            toughness: NumberExpr::Constant(0),
            ..
        }]
    ));
}

/// Proves an exact power and toughness restricts a target, and that an
/// unparsed restriction does not fall back to any creature.
#[test]
fn exact_power_toughness_target_compiles() {
    let card = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000180","name":"Generic Meek Aegis","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{1}, {T}: Target 1/1 creature gets +1/+2 until end of turn."}"#,
        &default_ruleset().expect("ruleset"),
    )
    .expect("exact power toughness target");
    let AbilityAst::ActivatedEffects {
        targets, effects, ..
    } = &card.abilities[0].ast
    else {
        panic!("activated ability");
    };
    assert_eq!(
        targets[0].predicate,
        TargetSpecPredicate::CreaturePowerToughness {
            power: 1,
            toughness: 1,
        }
    );
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::Pump {
            power: NumberExpr::Constant(1),
            toughness: NumberExpr::Constant(2),
            ..
        }]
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
        let AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets,
            ..
        } = &card.abilities[0].ast
        else {
            panic!("activated mana ability");
        };
        assert!(activation.mana_ability && activation.taps_source);
        assert!(targets.is_empty());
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
    let AbilityAst::ActivatedEffects {
        activation,
        effects,
        ..
    } = &card.abilities[0].ast
    else {
        panic!("charge activation");
    };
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
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::ChangeSourceCounters {
            counter: crate::CounterKind::Charge,
            amount: crate::ResolutionNumberExpression::Constant(1),
            maximum: None,
        }]
    ));
    let AbilityAst::ActivatedEffects {
        activation,
        effects,
        ..
    } = &card.abilities[1].ast
    else {
        panic!("mana activation");
    };
    assert!(activation.mana_ability);
    assert_eq!(activation.notes_mana_kind_slot, None);
    assert_eq!(
        activation.source_counter_cost,
        Some(crate::SourceCounterCostSpec {
            counter: crate::CounterKind::Charge,
            count: 1,
        })
    );
    assert!(matches!(
        effects.as_slice(),
        [crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            choices,
            recipient: crate::ResourceRecipient::ActivatingPlayer,
            stored_kind: Some(crate::ManaKindSource::NotedInteger(0)),
            dynamic_count: None,
            validation: false,
        })] if choices.is_empty()
    ));
    // The mana ability reads the note back from the same stored-integer slot
    // the noting activation records, over its own source object.
    let operations = card.abilities[1].program.operations.as_slice();
    let query = operations
        .iter()
        .find_map(|operation| match operation {
            Operation::Query {
                kind: QueryKind::ObjectStoredInteger,
                inputs,
                ..
            } => Some(inputs.as_slice()),
            _ => None,
        })
        .expect("stored-integer read");
    let [source, slot, default] = query else {
        panic!("object, slot and default operands");
    };
    assert_eq!(*source, card.abilities[1].program.parameters[1]);
    assert!(operations.contains(&Operation::ConstInt {
        out: *slot,
        value: 0,
    }));
    // No mana kind answers to the default, so an unnoted source adds nothing.
    assert!(operations.contains(&Operation::ConstInt {
        out: *default,
        value: -1,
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
    let AbilityAst::ActivatedEffects {
        activation,
        targets,
        effects,
        duration,
        ..
    } = &card.abilities[0].ast
    else {
        panic!("activated pump");
    };
    assert!(activation.taps_source);
    assert_eq!(*duration, Some(crate::EffectDuration::UntilEndOfTurn));
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].minimum, 1);
    assert_eq!(targets[0].maximum, 1);
    assert!(matches!(
        &targets[0].predicate,
        TargetSpecPredicate::PermanentCharacteristics {
            required_types,
            required_subtypes,
            controller: crate::TargetSpecControllerRelation::Any,
            owner: crate::TargetSpecOwnerRelation::Any,
            exclude_source: false,
            ..
        } if required_types == &[crate::PermanentType::Creature]
            && required_subtypes == &["Assembly-Worker"]
    ));
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::Pump {
            power: NumberExpr::Constant(1),
            toughness: NumberExpr::Constant(1),
            recipient: crate::EffectRecipient::Target,
        }]
    ));
}

#[path = "compiler_activated_cost_exhaust_tests.rs"]
mod exhaust_contracts;
