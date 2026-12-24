//! Printed activation windows retain both the turn and combat boundary.
use super::CompilePath;

#[test]
fn fixed_blight_cost_keeps_its_payment() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000e911", "name":"Generic Blight Cost",
        "layout":"normal", "mana_cost":"{1}", "type_line":"Artifact", "keywords":[],
        "oracle_text":"{T}, Blight 2: Draw a card."
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    assert_eq!(
        node.abilities[0].spec.additional_costs,
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::Blight(2)
        )]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        source.oracle_text.unwrap()
    );
}

#[test]
fn blight_cost_refuses_unproved_amounts() {
    use oracle_ir_grammar::model::ir::{Cost, CostKeyword, CostPart, Expr};
    for amount in [
        Some(Expr::Constant(0)),
        Some(Expr::Constant(-1)),
        Some(Expr::AnnouncedX),
        None,
    ] {
        let mut lowering = super::context::Lowering::default();
        assert!(
            super::activation::lower_cost(
                &mut lowering,
                &Cost {
                    parts: vec![CostPart::Keyword {
                        action: CostKeyword::Blight,
                        amount
                    }]
                }
            )
            .is_err()
        );
    }
    let mut lowering = super::context::Lowering::default();
    assert!(
        super::activation::lower_cost(
            &mut lowering,
            &Cost {
                parts: vec![
                    CostPart::Mana(vec![oracle_ir_grammar::model::ir::ManaSymbol::Generic(1)]),
                    CostPart::Keyword {
                        action: CostKeyword::Blight,
                        amount: Some(Expr::Constant(1))
                    },
                ]
            }
        )
        .is_err()
    );
}

#[test]
fn printed_own_turn_before_attackers_uses_the_exact_timing() {
    let card: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"0d059577-0790-4033-b719-a74b6a62262e", "name":"Shu Farmer",
        "layout":"normal", "type_line":"Creature — Human", "mana_cost":"{1}{W}",
        "power":"1", "toughness":"1",
        "oracle_text":"{T}: You gain 1 life. Activate only during your turn, before attackers are declared."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let farmer = result.unwrap();
    assert_eq!(
        farmer.abilities[0].spec.activation.as_ref().unwrap().timing,
        crate::ActivationTiming::ActivatorTurnBeforeAttackers
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&farmer)).unwrap();
    let catalog = crate::build_catalog(vec![farmer.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete());
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        card.oracle_text.unwrap()
    );
    crate::draft_evidence(&[farmer]).unwrap();
}

#[test]
fn exert_source_cost_matches_the_existing_activation_contract() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Exert this creature: Draw a card.",
        "{T}, Exert this creature: Draw a card.",
        "{1}, {T}, Exert this creature: Untap two target lands.",
        "{T}, Exert this creature: This creature deals 1 damage to target creature.",
        "{T}, Exert this creature: Create a 1/1 white Warrior creature token with vigilance.",
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000e801", "name":"Exert Cost Probe",
            "layout":"normal", "mana_cost":"{1}", "type_line":"Creature — Human",
            "power":"2", "toughness":"2", "keywords":["Exert"], "oracle_text":text,
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = result.unwrap();
        assert_eq!(node.abilities.len(), 1, "{text}");
        let node_ability = &node.abilities[0];
        if text.contains("Untap two target lands") {
            assert_eq!(node_ability.spec.targets.len(), 1);
            assert_eq!(node_ability.spec.targets[0].minimum, 2);
            assert_eq!(node_ability.spec.targets[0].maximum, 2);
            assert_two_target_untap(&node_ability.program);
        }
        assert_eq!(
            node_ability.spec.additional_costs,
            [crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::ExertSource
            )]
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

/// Check each binding from the announced group through the untap action.
fn assert_two_target_untap(program: &vizier_rules::Program) {
    use vizier_rules::{ActionKind, Operation, SelectorKind};
    let [ability] = program.parameters.as_slice() else {
        panic!("one ability parameter")
    };
    let ops = program.operations.as_slice();
    let (target, rest) = {
        let [
            Operation::ConstInt {
                out: group,
                value: 1,
            },
            target,
            rest @ ..,
        ] = ops
        else {
            panic!("group-one prefix")
        };
        let Operation::Select {
            selector: SelectorKind::LegalTargetsInGroup,
            inputs,
            ..
        } = target
        else {
            panic!("grouped targets")
        };
        assert_eq!(inputs.as_slice(), [*ability, *group]);
        (target, rest)
    };
    let Operation::Select {
        out: targets,
        maximum: 2,
        ..
    } = target
    else {
        panic!("two targets")
    };
    let [
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsFromTargets,
            inputs,
            maximum: 2,
        },
        Operation::ConstBool {
            out: tapped,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: action,
            continuation_slot: None,
            item_bound: 2,
        },
        Operation::Return,
    ] = rest
    else {
        panic!("untap operation sequence")
    };
    assert_eq!(inputs.as_slice(), [*targets]);
    assert_eq!(action.as_slice(), [*objects, *tapped]);
}

#[test]
fn exert_mana_ability_uses_typed_payment_and_program() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000e802", "name":"Exert Mana Probe",
        "layout":"normal", "mana_cost":"{1}", "type_line":"Creature — Human",
        "power":"2", "toughness":"2", "keywords":["Exert"],
        "oracle_text":"{T}, Exert this creature: Add {C}."
    }))
    .unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(
        ability.spec.additional_costs,
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::ExertSource
        )]
    );
    assert!(ability.spec.activation.as_ref().unwrap().mana_ability);
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::AddResource,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn exert_cost_refuses_other_objects_repetition_and_off_battlefield_activation() {
    use oracle_ir_grammar::model::ir::{Cost, CostPart, ObjectRef};
    let source = CostPart::Exert(ObjectRef::Source);
    let mut lowering = super::context::Lowering::default();
    let accepted = super::activation::lower_cost(
        &mut lowering,
        &Cost {
            parts: vec![CostPart::TapSymbol, source.clone()],
        },
    )
    .unwrap();
    assert!(accepted.taps_source);
    assert_eq!(
        accepted.additional_costs,
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::ExertSource
        )]
    );
    for parts in [
        vec![CostPart::Exert(ObjectRef::Candidate)],
        vec![source.clone(), source.clone()],
    ] {
        let mut lowering = super::context::Lowering::default();
        assert!(super::activation::lower_cost(&mut lowering, &Cost { parts }).is_err());
        assert!(!lowering.into_refusals().is_empty());
    }
    let mut lowering = super::context::Lowering::default();
    lowering.zones = Some(vec![crate::AbilityZone::Hand]);
    assert!(
        super::activation::lower_cost(
            &mut lowering,
            &Cost {
                parts: vec![source]
            }
        )
        .is_err()
    );
}

#[test]
fn fixed_source_counter_placement_uses_existing_cost_contract() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (type_line, text, counter) in [
        (
            "Artifact",
            "Put a charge counter on this artifact: Draw a card.",
            crate::CounterKind::Charge,
        ),
        (
            "Creature — Human",
            "Put a +1/+1 counter on this creature: Draw a card.",
            crate::CounterKind::PlusOnePlusOne,
        ),
        (
            "Creature — Human",
            "Put a -1/-1 counter on this creature: Untap this creature.",
            crate::CounterKind::MinusOneMinusOne,
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000e901", "name":"Counter Cost Probe",
            "layout":"normal", "mana_cost":"{1}", "type_line":type_line,
            "power":"2", "toughness":"2", "keywords":[], "oracle_text":text,
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = result.unwrap();
        let node_ability = &node.abilities[0];
        assert_eq!(
            node_ability.spec.additional_costs,
            [crate::AdditionalCostSpec::PutSourceCounters { counter, count: 1 }]
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn source_counter_cost_refuses_unproved_amounts_recipients_and_zones() {
    use oracle_ir_grammar::model::ir::{
        Cost, CostPart, CounterPlacement, Expr, ObjectRef, ObjectSet, Recipients,
    };
    let placement = |object, amount| CounterPlacement {
        recipients: Recipients::Objects(ObjectSet::One(object)),
        kind: oracle_ir::counter::CounterKind::PowerToughness(1, 1),
        amount,
        selection: None,
    };
    for placements in [
        vec![placement(ObjectRef::Source, Expr::Constant(0))],
        vec![placement(ObjectRef::Source, Expr::Constant(2))],
        vec![placement(ObjectRef::Source, Expr::AnnouncedX)],
        vec![placement(ObjectRef::Candidate, Expr::Constant(1))],
        vec![
            placement(ObjectRef::Source, Expr::Constant(1)),
            placement(ObjectRef::Source, Expr::Constant(1)),
        ],
    ] {
        let mut lowering = super::context::Lowering::default();
        assert!(
            super::activation::lower_cost(
                &mut lowering,
                &Cost {
                    parts: vec![CostPart::PutCounters(placements)]
                }
            )
            .is_err()
        );
        assert!(!lowering.into_refusals().is_empty());
    }
    let mut lowering = super::context::Lowering::default();
    lowering.zones = Some(vec![crate::AbilityZone::Hand]);
    assert!(
        super::activation::lower_cost(
            &mut lowering,
            &Cost {
                parts: vec![CostPart::PutCounters(vec![placement(
                    ObjectRef::Source,
                    Expr::Constant(1)
                )])]
            }
        )
        .is_err()
    );
}

#[test]
fn source_counter_placement_requires_controller_and_no_competing_source_cost() {
    use oracle_ir_grammar::model::ir::{
        self, Cost, CostPart, CounterPlacement, Expr, ObjectRef, ObjectSet, Recipients,
    };
    let placement = CostPart::PutCounters(vec![CounterPlacement {
        recipients: Recipients::Objects(ObjectSet::One(ObjectRef::Source)),
        kind: oracle_ir::counter::CounterKind::PowerToughness(1, 1),
        amount: Expr::Constant(1),
        selection: None,
    }]);
    let limits = |activators| ir::ActivationLimits {
        once: false,
        once_each_turn: false,
        sorcery: false,
        condition: None,
        activators,
        keyword: None,
        modifiers: Vec::new(),
    };
    let mut lowering = super::context::Lowering::default();
    assert!(
        super::activation::lower_activation(
            &mut lowering,
            &ir::ActivationOrigin::Ordinary,
            &Cost {
                parts: vec![placement.clone()]
            },
            &limits(Some(ir::PlayerSet::All))
        )
        .is_err()
    );
    let mut lowering = super::context::Lowering::default();
    assert!(
        super::activation::lower_activation(
            &mut lowering,
            &ir::ActivationOrigin::Ordinary,
            &Cost {
                parts: vec![placement.clone(), placement.clone()]
            },
            &limits(None)
        )
        .is_err()
    );
    let mut lowering = super::context::Lowering::default();
    assert!(
        super::activation::lower_activation(
            &mut lowering,
            &ir::ActivationOrigin::Ordinary,
            &Cost {
                parts: vec![
                    placement,
                    CostPart::Sacrifice {
                        objects: ObjectSet::One(ObjectRef::Source),
                        choose: None
                    }
                ]
            },
            &limits(None)
        )
        .is_err()
    );
}

#[test]
fn source_counter_mana_ability_binds_the_charge_cost() {
    use vizier_rules::{ActionKind, Operation};
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000e903", "name":"Counter Mana Probe",
        "layout":"normal", "mana_cost":"{1}", "type_line":"Artifact", "keywords":[],
        "oracle_text":"{T}, Put a charge counter on this artifact: Add {C}."
    }))
    .unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.spec.activation.as_ref().unwrap().mana_ability);
    assert!(matches!(
        ability.spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::PutSourceCounters {
            counter: crate::CounterKind::Charge,
            count: 1
        }]
    ));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            ..
        }
    )));
}

#[test]
fn blight_payment_does_not_supply_the_source_power() {
    use vizier_rules::{CaptureKind, Operation, QueryKind};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000e912", "name":"Source Power Grant",
        "layout":"normal", "mana_cost":"{4}{R}", "type_line":"Enchantment — Aura", "keywords":[],
        "oracle_text":"Enchant creature\nEnchanted creature has \"{T}, Blight 1: This creature deals damage equal to its power to any target.\""
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = result.unwrap();
    let program = &card.abilities.last().unwrap().program;
    let [capture] = program.captures.as_slice() else {
        panic!("{program:?}")
    };
    assert_eq!(capture.kind, CaptureKind::SourceAtCreation);
    let source = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::Capture { capture_tag, value } = op
                && *capture_tag == capture.tag
            {
                return Some(*value);
            }
            None
        })
        .expect("source parameter");
    assert!(program.parameters.contains(&source));
    assert!(program.operations.iter().any(|op| matches!(
        op, Operation::Query {kind: QueryKind::ObjectPower, inputs, ..}
            if inputs.as_slice() == [source]
    )));
}

#[test]
fn blight_activation_components_keep_payment_order_and_spell_refusal() {
    use oracle_ir_grammar::model::ir::{self, Cost, CostKeyword, CostPart, Expr, ManaSymbol};
    let blight = CostPart::Keyword {
        action: CostKeyword::Blight,
        amount: Some(Expr::Constant(2)),
    };
    let mana = CostPart::Mana(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Color(ir::ManaColor::White),
    ]);
    let sacrifice = CostPart::Sacrifice {
        choose: None,
        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
    };
    let limits: ir::ActivationLimits = serde_json::from_value(serde_json::json!({"once":false,"once_each_turn":false,"sorcery":false,"condition":null,"activators":null,"keyword":null,"modifiers":[]})).unwrap();
    for parts in [
        vec![mana.clone(), blight.clone()],
        vec![mana.clone(), CostPart::TapSymbol, blight.clone()],
        vec![mana.clone(), blight.clone(), sacrifice.clone()],
    ] {
        let cost = Cost { parts };
        let result = super::activation::lower_activation(
            &mut super::context::Lowering::default(),
            &ir::ActivationOrigin::Ordinary,
            &cost,
            &limits,
        )
        .unwrap();
        assert_eq!(
            result.additional_costs,
            [crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::Blight(2)
            )]
        );
        assert!(result.mana_cost.is_some());
        assert!(
            super::activation::lower_cost(&mut super::context::Lowering::default(), &cost).is_err()
        );
    }
    for parts in [
        vec![mana.clone(), sacrifice, blight.clone()],
        vec![blight.clone(), mana.clone()],
        vec![mana, blight.clone(), blight],
    ] {
        assert!(
            super::activation::lower_activation(
                &mut super::context::Lowering::default(),
                &ir::ActivationOrigin::Ordinary,
                &Cost { parts },
                &limits
            )
            .is_err()
        );
    }
}

#[test]
fn counter_defined_x_binds_mana_at_activation_and_rejects_other_comparisons() {
    use oracle_ir_grammar::model::ir::{self, Cost, CostPart, ManaSymbol};
    let mut limits: ir::ActivationLimits = serde_json::from_value(serde_json::json!({"once":false,"once_each_turn":false,"sorcery":false,"condition":null,"activators":null,"keyword":null,"modifiers":[{"kind":"ActivationRule","args":{"XIs":{"kind":"Compare","args":{"comparison":"Equal","value":{"kind":"CountCounters","args":{"information":"CurrentOrLastKnown","kind":{"Named":"PinCounter"},"recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}}}}}}}}]})).unwrap();
    let cost = Cost {
        parts: vec![
            CostPart::Mana(vec![ManaSymbol::X, ManaSymbol::X]),
            CostPart::TapSymbol,
        ],
    };
    let result = super::activation::with_variable_mana(
        &mut super::context::Lowering::default(),
        &ir::ActivationOrigin::Ordinary,
        &cost,
        &limits,
        true,
    )
    .unwrap();
    assert!(result.variable_mana_cost_counter.is_some());
    assert_eq!(
        result.mana_cost.unwrap().symbols,
        [crate::ManaSymbol::Variable, crate::ManaSymbol::Variable]
    );
    if let [
        ir::Change::ActivationRule(ir::ActivationRule::XIs(ir::NumberTest::Compare {
            comparison,
            ..
        })),
    ] = limits.modifiers.as_mut_slice()
    {
        *comparison = ir::Comparison::GreaterOrEqual;
    } else {
        panic!("expected X comparison");
    }
    assert!(
        super::activation::with_variable_mana(
            &mut super::context::Lowering::default(),
            &ir::ActivationOrigin::Ordinary,
            &cost,
            &limits,
            true
        )
        .is_err()
    );
}

#[test]
fn source_counter_mana_and_sacrificed_object_value_compile_normally() {
    use vizier_rules::{ActionKind, Operation, QueryKind, ValueType};
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let sources = [
        serde_json::json!({
            "oracle_id":"3a21a6ae-b2f2-4f0c-acfd-5f3e8d63fd2f", "name":"Wall of Roots",
            "layout":"normal", "type_line":"Creature — Plant Wall", "mana_cost":"{1}{G}",
            "power":"0", "toughness":"5", "keywords":["Defender"],
            "oracle_text":"Defender\nPut a -0/-1 counter on this creature: Add {G}. Activate only once each turn."
        }),
        serde_json::json!({
            "oracle_id":"cb6465f9-dcf8-4258-aa18-661ad252b58b", "name":"Priest of Yawgmoth",
            "layout":"normal", "type_line":"Creature — Phyrexian Human Cleric", "mana_cost":"{1}{B}",
            "power":"1", "toughness":"2", "keywords":[],
            "oracle_text":"{T}, Sacrifice an artifact: Add an amount of {B} equal to the sacrificed artifact's mana value."
        }),
    ];
    for (index, source) in sources.into_iter().enumerate() {
        let source: crate::CardSource = serde_json::from_value(source).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|ability| {
                ability
                    .spec
                    .activation
                    .as_ref()
                    .is_some_and(|activation| activation.mana_ability)
            })
            .unwrap();
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                ..
            }
        )));
        if index == 0 {
            assert_eq!(
                ability.spec.activation.as_ref().unwrap().tracking,
                crate::ActivationTracking::OnceEachTurn
            );
            assert!(
                matches!(ability.spec.additional_costs.as_slice(), [crate::AdditionalCostSpec::PutSourceCounters { counter, count: 1 }] if counter.source_name() == "-0/-1")
            );
        } else {
            assert!(
                matches!(ability.spec.additional_costs.as_slice(), [crate::AdditionalCostSpec::Sacrifice(crate::TargetSpecPredicate::PermanentTypes(types))] if types == &[crate::PermanentType::Artifact])
            );
            assert_eq!(
                ability
                    .program
                    .parameters
                    .iter()
                    .map(|p| p.value_type)
                    .collect::<Vec<_>>(),
                [ValueType::Player, ValueType::Object]
            );
            assert!(ability.program.operations.iter().any(|operation| matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::ObjectManaValue,
                    ..
                }
            )));
        }
        rules.verify(&ability.program).unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn exert_mana_choice_keeps_exact_amount_and_domain() {
    use vizier_rules::{ActionKind, Operation};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"de89ef8f-ef6a-4f95-9c38-5debc06e1d74", "name":"Oasis Ritualist",
        "layout":"normal", "type_line":"Creature — Snake Druid", "mana_cost":"{3}{G}",
        "power":"2", "toughness":"4", "keywords":["Exert"],
        "oracle_text":"{T}: Add one mana of any color.\n{T}, Exert this creature: Add two mana of any one color. (An exerted creature won't untap during your next untap step.)"
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.spec.additional_costs
                == [crate::AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::ExertSource,
                )]
        })
        .unwrap();
    let activation = ability.spec.activation.as_ref().unwrap();
    assert!(activation.mana_ability && activation.taps_source);
    assert_eq!(activation.mana_kind_choices, crate::ManaColor::ALL);
    let inputs = ability
        .program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::ApplyAction {
                kind: ActionKind::AddValidatedResource,
                inputs,
                ..
            } = operation
            {
                Some(inputs)
            } else {
                None
            }
        })
        .unwrap();
    assert!(ability.program.operations.iter().any(
        |operation| matches!(operation, Operation::ConstInt { out, value: 2 } if *out == inputs[2])
    ));
    rules.verify(&ability.program).unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
