//! Node lowering of triggered and static mechanics.

fn source(type_line: &str, text: &str, keywords: &[&str]) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f201",
        "name": "Trigger Probe",
        "layout": "normal",
        "mana_cost": "{2}",
        "type_line": type_line,
        "oracle_text": text,
        "power": type_line.contains("Creature").then_some("1"),
        "toughness": type_line.contains("Creature").then_some("1"),
        "keywords": keywords,
    }))
    .expect("card source")
}

#[test]
fn ravenous_normal_path_binds_casting_x_and_conditional_draw() {
    use super::CompilePath;
    use vizier_rules::{ActionKind, Operation, ProposalKind, ValueType};

    let mut input = source(
        "Creature — Beast",
        "Ravenous (This creature enters with X +1/+1 counters on it. If X is 5 or more, draw a card when it enters.)",
        &["Ravenous"],
    );
    input.mana_cost = Some("{X}{G}".to_owned());
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let entry = card
        .abilities
        .iter()
        .find(|a| a.mechanic_id == "keyword.ravenous.entry")
        .unwrap();
    assert_eq!(
        vizier_content_magic::decode_static_operation(&entry.program).unwrap(),
        crate::StaticOperation::EntersWithVariableCounters {
            counter: crate::CounterKind::PlusOnePlusOne
        }
    );
    assert_eq!(entry.program.parameters.len(), 2);
    assert_eq!(entry.program.parameters[1].value_type, ValueType::Int);
    assert!(entry.program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::PutEntryCounters, inputs, .. }
            if inputs[2] == entry.program.parameters[1])));
    let draw = card
        .abilities
        .iter()
        .find(|a| a.mechanic_id == "keyword.ravenous.draw")
        .unwrap();
    let trigger = draw.spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.intervening_condition,
        Some(crate::TriggerConditionSpec::SourceChosenXAtLeast { minimum: 5 })
    );
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
    assert!(draw.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).unwrap(), "Ravenous");
}

#[test]
fn ravenous_refuses_parameters_it_does_not_define() {
    use oracle_ir_grammar::model::ir;
    let ability = ir::Ability::Mechanic {
        mechanic: ir::Mechanic::Ravenous,
        cost: None,
        amount: Some(ir::Expr::Constant(2)),
        filter: None,
    };
    let mut lowering = super::context::Lowering::default();
    assert!(super::frame::lower_ability(&mut lowering, &ability).is_err());
    assert_eq!(
        lowering.into_refusals()[0].capability,
        super::context::NodeCapability::Slot("keyword parameter")
    );
}

#[test]
fn exploit_entry_normal_path_binds_the_sacrifice_and_provenance_action() {
    use super::CompilePath;
    use vizier_rules::{ActionKind, Operation, ValueType};

    let source = source(
        "Creature — Zombie",
        "Exploit (When this creature enters, you may sacrifice a creature.)",
        &["Exploit"],
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|a| a.mechanic_id == "keyword.exploit")
        .unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert_eq!(trigger.from_zone, None);
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
    let sacrifice = trigger.resolution_sacrifice.as_ref().unwrap();
    assert_eq!(sacrifice.minimum, 0);
    assert!(!sacrifice.exclude_source);
    assert_eq!(
        sacrifice.controller,
        crate::TriggerPlayer::AbilityController
    );
    assert_eq!(
        sacrifice.predicate,
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
    );
    assert_eq!(
        ability.program.parameters[0].value_type,
        ValueType::ObjectSet
    );
    let [
        Operation::ForEach {
            collection,
            item,
            maximum: 1,
            operations,
            ..
        },
        Operation::Return,
    ] = ability.program.operations.as_slice()
    else {
        panic!("exploit program")
    };
    assert_eq!(*collection, ability.program.parameters[0]);
    let [
        Operation::AsTarget { out, input },
        Operation::ApplyAction {
            kind: ActionKind::Exploit,
            inputs,
            ..
        },
    ] = operations.as_slice()
    else {
        panic!("exploit action")
    };
    assert_eq!(input, item);
    assert_eq!(inputs, &vec![*out]);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn exploit_threshold_normal_path_preserves_departed_toughness_and_owners() {
    use super::CompilePath;
    let card = source(
        "Creature — Snake Wizard",
        "Exploit (When this creature enters, you may sacrifice a creature.)\nWhen this creature exploits a creature, return to their owners' hands all creatures your opponents control with toughness less than the exploited creature's toughness.",
        &["Exploit"],
    );
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{:?}", grammar.audit_nodes(&card));
    let compiled = result.unwrap();
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability.spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.zone_change_reason == crate::ZoneChangeReasonFilter::ExploitedBySource
            })
        })
        .unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, None);
    assert_eq!(
        ability.program,
        vizier_content_magic::exploit::return_smaller_program()
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(catalog.abilities.iter().any(|ability| {
        ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            == Some(&vizier_content_magic::exploit::return_smaller_program())
    }));
}

#[test]
fn exploit_pair_and_threshold_refuse_different_operands() {
    use oracle_ir_grammar::model::ir;
    let mut event = serde_json::json!({"Pair":{
        "event":"Exploits", "objects":{"kind":"SameObject","args":{"kind":"Source"}},
        "others":{"kind":"CardType","args":"Creature"}
    }});
    let parse = |json| serde_json::from_value::<ir::EventSpec>(json).unwrap();
    let mut lowering = super::context::Lowering::default();
    assert!(super::trigger::lower_event(&mut lowering, &parse(event.clone())).is_ok());
    // The trigger tests the sacrificed creature, which can be an artifact
    // too. Only the source of the ability exploits.
    event["Pair"]["others"]["args"] = "Artifact".into();
    let trigger = super::trigger::lower_event(&mut lowering, &parse(event.clone())).unwrap();
    assert!(trigger.spec.object_filter.is_some());
    event["Pair"]["objects"] = serde_json::json!({"kind":"CardType","args":"Creature"});
    assert!(super::trigger::lower_event(&mut lowering, &parse(event)).is_err());
    let mut test = serde_json::json!({"kind":"Compare","args":{
        "comparison":"Less", "value":{"kind":"ObjectProperty","args":{
            "object":{"kind":"EventOther"},"property":"Toughness","information":"CurrentOrLastKnown"
        }}
    }});
    let parse = |json| serde_json::from_value::<ir::NumberTest>(json).unwrap();
    assert!(super::values::less_than_exploited_toughness(&parse(
        test.clone()
    )));
    test["args"]["value"]["args"]["object"]["kind"] = "EventSubject".into();
    assert!(!super::values::less_than_exploited_toughness(&parse(test)));

    let mut filter = serde_json::json!({"kind":"AllOf","args":[
        {"kind":"CardType","args":"Creature"},
        {"kind":"ControlledBy","args":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}},
        {"kind":"Property","args":{"property":"Toughness","test":{
            "kind":"Compare","args":{"comparison":"Less","value":{"kind":"ObjectProperty","args":{
                "object":{"kind":"EventOther"},"property":"Toughness","information":"CurrentOrLastKnown"
            }}}
        }}}
    ]});
    let parse = |json| serde_json::from_value::<ir::ObjectFilter>(json).unwrap();
    assert!(super::filter::opponents_creatures_below_exploited(&parse(
        filter.clone()
    )));
    filter["args"][1]["args"]["kind"] = "One".into();
    assert!(!super::filter::opponents_creatures_below_exploited(&parse(
        filter
    )));
}

#[test]
fn exploit_death_reads_provenance_of_the_other_creature() {
    let card = source(
        "Creature — Zombie Bird",
        "Flying\nExploit (When this creature enters, you may sacrifice a creature.)\nWhenever another creature you control dies, put a +1/+1 counter on this creature. It gains haste until end of turn if it exploited that creature.",
        &["Flying", "Exploit"],
    );
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        grammar.audit_nodes(&card)
    );
    let node = result.unwrap();
    let death = node
        .abilities
        .iter()
        .find(|ability| {
            ability.trigger_captures.as_deref() == Some(&[crate::TriggerCapture::ExploitedBySource])
        })
        .unwrap();
    assert!(
        death
            .program
            .operations
            .iter()
            .any(|op| matches!(op, vizier_rules::Operation::If { .. }))
    );
    let mut changed = death.program.clone();
    let vizier_rules::Operation::ValidateTarget { target_spec, .. } = &mut changed.operations[0]
    else {
        panic!("live source validation")
    };
    *target_spec = vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC;
    assert!(!vizier_content_magic::exploit::has_death_haste(&changed));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert!(
        report
            .plain_text(&catalog)
            .unwrap()
            .contains("if it exploited that creature")
    );
}

#[test]
fn exploit_rejects_unconsumed_parameters() {
    use oracle_ir_grammar::model::ir;
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Mechanic", "args":{
            "mechanic":"Exploit", "amount":{"kind":"Constant","args":2},
            "cost":null, "filter":null
        }
    }))
    .unwrap();
    assert!(
        super::frame::lower_ability(&mut super::context::Lowering::default(), &ability).is_err()
    );
}

fn admit_mechanic(type_line: &str, text: &str, keywords: &[&str]) {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let source = source(type_line, text, keywords);
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn toxic_and_dredge_admit_static_abilities() {
    admit_mechanic("Creature — Human", "Toxic 1", &["Toxic"]);
    admit_mechanic("Creature — Human", "Toxic 3", &["Toxic"]);
    admit_mechanic("Creature — Human", "Dredge 3", &["Dredge"]);
}

#[test]
fn replacement_mechanics_admit_catalog() {
    for (text, keyword) in [
        ("Bloodthirst 2", "Bloodthirst"),
        ("Bloodthirst X", "Bloodthirst"),
        ("Modular 2", "Modular"),
        ("Fading 3", "Fading"),
    ] {
        admit_mechanic("Creature — Human", text, &[keyword]);
    }
}

#[test]
fn triggered_mechanics_admit_catalog() {
    for (text, keyword) in [
        ("Echo {2}", "Echo"),
        ("Fabricate 1", "Fabricate"),
        ("Fabricate 3", "Fabricate"),
        ("Cumulative upkeep {1}", "Cumulative upkeep"),
        ("Cumulative upkeep {U}", "Cumulative upkeep"),
        ("Cumulative upkeep—Pay 1 life.", "Cumulative upkeep"),
        ("Cumulative upkeep—Pay 2 life.", "Cumulative upkeep"),
        ("Exalted", "Exalted"),
        ("Bushido 1", "Bushido"),
        ("Bushido 2", "Bushido"),
        ("Persist", "Persist"),
        ("Undying", "Undying"),
        ("Soulshift 3", "Soulshift"),
        ("Evolve", "Evolve"),
        ("Renown 1", "Renown"),
        ("Renown 2", "Renown"),
    ] {
        admit_mechanic("Creature — Human", text, &[keyword]);
    }
    admit_mechanic("Instant", "Storm", &["Storm"]);
    admit_mechanic("Instant", "Casualty 2", &["Casualty"]);
}

#[test]
fn cumulative_upkeep_places_the_typed_counter_through_normal_compilation() {
    use super::CompilePath;
    let mut card = source(
        "Creature — Elemental",
        "Cumulative upkeep—Put a -1/-1 counter on this creature. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)",
        &["Cumulative upkeep"],
    );
    card.oracle_id = "28f70f86-19a9-4811-bc10-423a05842d39".parse().unwrap();
    card.name = "Aboroth".to_owned();
    let rules = crate::default_ruleset().unwrap();
    let reader = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = reader.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let compiled = result.unwrap();
    let payment = compiled
        .abilities
        .iter()
        .find_map(|ability| ability.spec.trigger.as_ref()?.resolution_payment.as_ref())
        .unwrap();
    assert!(matches!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::PerSourceCounterPlacement {
            counter: crate::CounterKind::Age,
            placed_counter: crate::CounterKind::MinusOneMinusOne,
            amount: 1,
        }
    ));
    assert!(
        compiled
            .abilities
            .iter()
            .any(|ability| ability.payment_preparation_program.is_some())
    );
}

#[test]
fn cumulative_upkeep_mixed_payment_metadata() {
    use super::CompilePath;
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = source(
        "Creature — Human",
        "Cumulative upkeep—Pay {B} and 1 life.",
        &["Cumulative upkeep"],
    );
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{:?}", grammar.audit_nodes(&card));
    let compiled = result.unwrap();
    let ability = &compiled.abilities[0];
    let payment = ability
        .spec
        .trigger
        .as_ref()
        .unwrap()
        .resolution_payment
        .as_ref()
        .unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert!(matches!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::PerSourceCounterAndLife {
            counter: crate::CounterKind::Age,
            life: 1,
            ..
        }
    ));
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    assert!(ability.payment_preparation_program.is_some());
}

#[test]
fn cumulative_upkeep_rejects_nonunit_sacrifice_and_zero_life() {
    for cost in [
        serde_json::json!({"parts":[{"Mana":[{"Color":"Black"}]},{"Life":{"kind":"Constant","args":0}}]}),
        serde_json::json!({"parts":[{"Sacrifice":{"choose":{"Exactly":{"kind":"Constant","args":2}},"objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"CardType","args":"Land"}}}}}]}),
    ] {
        let ability: oracle_ir_grammar::model::ir::Ability = serde_json::from_value(serde_json::json!({
            "kind":"Mechanic", "args":{"mechanic":"CumulativeUpkeep","amount":null,"filter":null,"cost":cost}
        })).unwrap();
        assert!(
            super::frame::lower_ability(&mut super::context::Lowering::default(), &ability)
                .is_err()
        );
    }
}

#[test]
fn cumulative_upkeep_refuses_counter_placement_on_another_object() {
    let ability: oracle_ir_grammar::model::ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Mechanic", "args": {"mechanic":"CumulativeUpkeep", "amount":null, "filter":null,
            "cost":{"parts":[{"PutCounters":[{"amount":{"kind":"Constant","args":1},"kind":{"PowerToughness":[-1,-1]},"recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},"selection":null}]}]}}
    })).unwrap();
    assert!(
        super::frame::lower_ability(&mut super::context::Lowering::default(), &ability).is_err()
    );
}

#[test]
fn granted_mechanics_preserve_companion_metadata() {
    use super::CompilePath;
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, upkeep) in [
        ("Green creatures have \"Cumulative upkeep {1}.\"", true),
        ("Other creatures you control have melee.", false),
    ] {
        let card = source("Enchantment", text, &[]);
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}");
        let card = result.unwrap();
        let companion = card
            .abilities
            .iter()
            .find(|ability| !ability.intrinsic)
            .unwrap();
        let trigger = companion.spec.trigger.as_ref().unwrap();
        if upkeep {
            let payment = trigger.resolution_payment.as_ref().unwrap();
            assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
            assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
            assert!(matches!(
                payment.cost,
                crate::ResolutionPaymentCostSpec::PerSourceCounter {
                    counter: crate::CounterKind::Age,
                    ..
                }
            ));
            assert!(companion.payment_preparation_program.is_some());
        } else {
            assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
            assert_eq!(trigger.subject, crate::TriggerSubject::Source);
            assert_eq!(
                companion.spec.duration,
                Some(crate::EffectDuration::UntilEndOfTurn)
            );
            assert!(!companion.continuous_programs.is_empty());
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn granted_mechanics_refuse_invalid_operands() {
    let parse =
        |value| serde_json::from_value::<oracle_ir_grammar::model::ir::Ability>(value).unwrap();
    for value in [
        serde_json::json!({"kind":"Mechanic","args":{"mechanic":"Melee","amount":{"kind":"Constant","args":2},"cost":null,"filter":null}}),
        serde_json::json!({"kind":"Mechanic","args":{"mechanic":"CumulativeUpkeep","amount":null,"cost":null,"filter":null}}),
    ] {
        assert!(
            super::attachment::lower_granted(
                &mut super::context::Lowering::default(),
                &parse(value)
            )
            .is_err()
        );
    }
}

#[test]
fn defending_player_optional_draw_uses_captured_player() {
    use super::CompilePath;
    let card = source(
        "Creature — Serpent",
        "Flying\nWhenever this creature attacks, defending player may draw a card.",
        &["Flying"],
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = result.unwrap();
    let trigger = card
        .abilities
        .iter()
        .find(|a| a.spec.trigger.is_some())
        .unwrap();
    assert!(matches!(
        trigger.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::DefendingPlayer])
    ));
    assert!(trigger.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::MayDrawCards,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn defending_player_optional_draw_refuses_a_different_recipient() {
    let ability: oracle_ir_grammar::model::ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Triggered", "args":{
            "announcement":{"modes":null,"targets":[]},
            "event":{"Object":{"event":"Attacks","objects":{"kind":"SameObject","args":{"kind":"Source"}}}},
            "intervening_if":null,"limits":{"per_turn":null,"total":null},
            "body":{"instructions":[{"kind":"Optional","args":{
                "decider":{"kind":"DefendingPlayerOf","args":{"kind":"Source"}},
                "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,
                    "operation":{"kind":"Draw","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":1}}}
                }}]}
            }}]}
        }
    })).unwrap();
    assert!(
        super::frame::lower_ability(&mut super::context::Lowering::default(), &ability).is_err()
    );
}

#[test]
fn granted_untap_draw_keeps_one_observation_per_turn() {
    let ability: oracle_ir_grammar::model::ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Triggered", "args":{
            "announcement":{"modes":null,"targets":[]},
            "event":{"Object":{"event":"BecomesUntapped","objects":{"kind":"SameObject","args":{"kind":"Source"}}}},
            "intervening_if":null,"limits":{"per_turn":1,"total":null},
            "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,
                "operation":{"kind":"Draw","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":1}}}
            }}]}
        }
    })).unwrap();
    let granted =
        super::attachment::lower_granted(&mut super::context::Lowering::default(), &ability)
            .unwrap();
    let super::frame::NodeAbility::Triggered(triggered) = granted.ability else {
        panic!("granted trigger")
    };
    assert_eq!(
        triggered.trigger.spec.subject,
        crate::TriggerSubject::Source
    );
    assert_eq!(
        triggered.trigger.spec.observation_condition,
        Some(crate::TriggerObservationCondition::OnlyOnceEachTurn)
    );
    assert!(triggered.body.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Draw,
            ..
        }
    )));
}

#[test]
fn granted_cumulative_upkeep_with_intrinsic_upkeep_preserves_payment() {
    let card = source(
        "Enchantment",
        "Cumulative upkeep {U}\nGreen creatures have \"Cumulative upkeep {1}.\"",
        &["Cumulative upkeep"],
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let result = compiler.compile(&card, &rules).unwrap();
    let companion = result
        .abilities
        .iter()
        .find(|ability| !ability.intrinsic)
        .unwrap();
    assert!(
        companion
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .resolution_payment
            .is_some()
    );
}

/// "They" is the enchanted player who draws. The attached player filters the
/// event, and the observer stores it by role for the body that names it
/// (rules 603.2 and 608.2h).
#[test]
fn enchanted_draw_observer_names_the_drawing_player_by_role() {
    use super::CompilePath;
    use vizier_content_magic::{EventRole, event_parameter};
    use vizier_rules::{Operation, ProposalKind};
    let card = source(
        "Enchantment — Aura",
        "Enchant player\nWhenever enchanted player draws a card, they lose 2 life and you gain 2 life.",
        &["Enchant"],
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .expect("trigger");
    let trigger = ability.spec.trigger.as_ref().expect("trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::DrawCard);
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::AttachedController
    );
    assert_eq!(trigger.subject, crate::TriggerSubject::Any);
    assert_eq!(trigger.observation_condition, None);
    let program = &ability.program;
    let drawer = event_parameter(program, EventRole::Player).expect("the drawing player");
    let number = |register| {
        program.operations.iter().find_map(|operation| {
            if let Operation::ConstInt { out, value } = operation
                && *out == register
            {
                Some(*value)
            } else {
                None
            }
        })
    };
    let changes: Vec<_> = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs,
            } = operation
            {
                Some((inputs[0], number(inputs[1])))
            } else {
                None
            }
        })
        .collect();
    let [(loser, Some(-2)), (gainer, Some(2))] = changes.as_slice() else {
        panic!("{program:?}")
    };
    assert_eq!(*loser, drawer, "{program:?}");
    assert_ne!(*gainer, drawer, "{program:?}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

/// Only the draw observer filters by the attached player.
#[test]
fn another_player_event_does_not_observe_the_enchanted_player() {
    let audits = super::tests::audit(
        "Enchantment — Aura",
        "Whenever enchanted player discards a card, they lose 2 life.",
    );
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability == super::NodeCapability::Slot("discarding player")),
        "{audits:?}"
    );
}

#[test]
fn cumulative_upkeep_land_payment_keeps_counter_scaled_selection() {
    use super::CompilePath;
    use vizier_rules::{ActionKind, Operation};
    let card = source(
        "Creature — Kraken",
        "Cumulative upkeep—Sacrifice a land.",
        &["Cumulative upkeep"],
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    let payment = ability
        .spec
        .trigger
        .as_ref()
        .unwrap()
        .resolution_payment
        .as_ref()
        .unwrap();
    assert!(
        matches!(&payment.cost, crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
        destination: crate::AbilityZone::Graveyard, selection, minimum: 0,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS, exact_source_counter: Some(crate::CounterKind::Age), ..
    } if selection.permanent_types == [crate::PermanentType::Land] && selection.controller == Some(crate::TriggerPlayer::AbilityController))
    );
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    let preparation = ability.payment_preparation_program.as_ref().unwrap();
    assert!(preparation.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CounterChange,
            ..
        }
    )));
    assert!(preparation.operations.iter().any(|op| matches!(op,
        Operation::ConstInt { value, .. } if *value == crate::CounterKind::Age.runtime_tag()
    )));
    assert!(
        ability
            .payment_alternate_program
            .as_ref()
            .unwrap()
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn casualty_loyalty_x_binds_the_cast_election_and_copy_modifications() {
    use super::frame::NodeAbility;
    use oracle_ir_grammar::model::ir;
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Mechanic", "args":{"mechanic":"CasualtyX", "cost":null,"amount":null,"filter":null}
    }))
    .unwrap();
    let node =
        super::frame::lower_ability(&mut super::context::Lowering::default(), &ability).unwrap();
    if let NodeAbility::Group(group) = node {
        assert_eq!(group.parts.len(), 1);
        if let NodeAbility::Triggered(trigger) = &group.parts[0].ability {
            assert_eq!(
                trigger.trigger.spec.intervening_condition,
                Some(crate::TriggerConditionSpec::SourceCasualtyVariablePaid)
            );
            assert_eq!(
                trigger.body.program,
                vizier_content_magic::casualty::copy_with_loyalty_x_program()
            );
            assert_eq!(trigger.zones, Some(vec![crate::AbilityZone::Stack]));
        } else {
            panic!("expected cast trigger");
        }
    } else {
        panic!("expected mechanic group");
    }
    let mut invalid = ability;
    if let ir::Ability::Mechanic { amount, .. } = &mut invalid {
        *amount = Some(ir::Expr::Constant(1));
    }
    assert!(
        super::frame::lower_ability(&mut super::context::Lowering::default(), &invalid).is_err()
    );
}
