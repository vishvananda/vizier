use super::CompilePath;
use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, Operation, Register, ValueType};

#[test]
fn chosen_counter_move_emits_the_program_and_renders() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (id, name, mana, type_line, power, toughness, text) in [
        (
            "d27bb97d-286b-4947-8d7b-443e4df93319",
            "Nesting Grounds",
            None,
            "Land",
            None,
            None,
            "{T}: Add {C}.\n{1}, {T}: Move a counter from target permanent you control onto a second target permanent. Activate only as a sorcery.",
        ),
        (
            "3f03d0e6-c7c0-484c-bb65-b8cbf0bd802b",
            "Leech Bonder",
            Some("{2}{U}"),
            "Creature — Merfolk Soldier",
            Some("3"),
            Some("3"),
            "This creature enters with two -1/-1 counters on it.\n{U}, {Q}: Move a counter from target creature onto a second target creature. ({Q} is the untap symbol.)",
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":id, "name":name, "layout":"normal", "mana_cost":mana,
            "type_line":type_line, "power":power, "toughness":toughness,
            "oracle_text":text, "keywords":[]
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let node = result.unwrap();
        node.abilities
            .iter()
            .find(|ability| ability.program == vizier_content_magic::move_chosen_counter_program())
            .expect("counter move program");
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
    }
}

#[test]
fn triggered_counter_choice_requires_one_counter_and_the_controller() {
    let mut wrong_player = move_operation();
    if let ir::Operation::MoveCounters { actor, .. } = &mut wrong_player {
        *actor = ir::PlayerSet::All;
    }
    let mut wrong_count = move_operation();
    if let ir::Operation::MoveCounters { amount, .. } = &mut wrong_count {
        *amount = ir::MovedCounters::Exactly(ir::Expr::Constant(2));
    }
    for operation in [wrong_player, wrong_count] {
        let mut frame = scope();
        frame.resolution = super::bindings::Resolution::Triggered;
        frame.optional_payment_context = true;
        frame.branch_blocks = 1;
        frame.emitter.open_block();
        assert!(
            super::operation::lower_operation(
                &mut super::context::Lowering::default(),
                &mut frame,
                &operation
            )
            .is_err()
        );
        assert!(frame.optional_counter_transfer.is_none());
    }
}

#[test]
fn triggered_counter_choice_uses_the_announced_or_observed_pair() {
    use vizier_rules::{ActionKind, DecisionKind, QueryKind, SelectorKind};

    fn collect<'a>(ops: &'a [Operation], out: &mut Vec<&'a Operation>) {
        for op in ops {
            out.push(op);
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = op
            {
                collect(then_operations, out);
                collect(else_operations, out);
            }
        }
    }

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (targets, json) in [
        (
            false,
            r#"{"oracle_id":"a87abe7a-fee9-45fd-b3d8-896e43ed6b3c","name":"Agent's Toolkit","mana_cost":"{1}{G}{U}","layout":"normal","type_line":"Artifact — Clue","oracle_text":"This artifact enters with a +1/+1 counter, a flying counter, a deathtouch counter, and a shield counter on it. (If it would be dealt damage or destroyed, remove a shield counter from it instead.)\nWhenever a creature you control enters, you may move a counter from this artifact onto that creature.\n{2}, Sacrifice this artifact: Draw a card.","keywords":[],"power":null,"toughness":null}"#,
        ),
        (
            true,
            r#"{"oracle_id":"e8fbcafd-3617-4cd7-b55d-457fb7b60162","name":"Tidus, Yuna's Guardian","mana_cost":"{G}{W}{U}","layout":"normal","type_line":"Legendary Creature — Human Warrior","oracle_text":"At the beginning of combat on your turn, you may move a counter from target creature you control onto a second target creature you control.\nCheer — Whenever one or more creatures you control with counters on them deal combat damage to a player, you may draw a card and proliferate. Do this only once each turn.","keywords":["Proliferate","Cheer"],"power":"3","toughness":"3"}"#,
        ),
    ] {
        let source: crate::CardSource = serde_json::from_str(json).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let mut operations = Vec::new();
        for ability in &card.abilities {
            collect(&ability.program.operations, &mut operations);
        }
        let mut transfers = 0;
        for triple in operations.windows(3) {
            if let [
                Operation::Select {
                    selector: SelectorKind::CounterKindsForTransfer,
                    out,
                    inputs,
                    ..
                },
                Operation::Choose {
                    kind: DecisionKind::CounterKind,
                    options,
                    out: chosen,
                    player,
                    ..
                },
                Operation::ApplyAction {
                    kind: ActionKind::TransferChosenCounters,
                    inputs: action,
                    ..
                },
            ] = triple
            {
                assert_eq!(out, options);
                assert_eq!(player.value_type, ValueType::Player);
                assert_eq!(&action[..2], inputs.as_slice());
                assert_eq!(&action[2], chosen);
                assert_ne!(inputs[0], inputs[1]);
                transfers += 1;
            }
        }
        assert_eq!(transfers, 1);
        assert!(operations.iter().any(|op| matches!(
            op,
            Operation::Choose {
                kind: DecisionKind::Boolean,
                ..
            }
        )));
        if targets {
            assert!(operations.iter().any(|op| matches!(
                op,
                Operation::Query {
                    kind: QueryKind::AbilityActionUntaken,
                    ..
                }
            )));
            for expected in [ActionKind::TakeAbilityAction, ActionKind::Proliferate] {
                assert!(operations.iter().any(|op| matches!(
                    op, Operation::ApplyAction { kind, .. } if *kind == expected
                )));
            }
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

fn move_operation() -> ir::Operation {
    serde_json::from_value(serde_json::json!({"kind":"MoveCounters", "args":{
        "actor":{"kind":"One","args":{"kind":"AbilityController"}},
        "from":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},
        "to":{"kind":"One","args":{"kind":"Target","args":{"slot":1,"index":0}}},
        "kind":null,"amount":"One"
    }}))
    .unwrap()
}

fn scope() -> super::bindings::Scope {
    let mut scope = super::bindings::Scope {
        resolution: super::bindings::Resolution::Activated,
        ..Default::default()
    };
    for slot in 0..2 {
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(slot, 0, target, true);
        scope.emitter.require(Capability::TargetValidation);
        scope.emitter.push(Operation::ValidateTarget {
            target,
            target_spec: u32::from(slot) + 1,
        });
    }
    scope.emitter.begin_body();
    scope
}

#[test]
fn chosen_counter_move_refuses_unsupported_operands_and_frames() {
    let original = move_operation();
    let mut reversed = original.clone();
    if let ir::Operation::MoveCounters { from, to, .. } = &mut reversed {
        std::mem::swap(from, to);
    }
    let mut other_actor = original.clone();
    if let ir::Operation::MoveCounters { actor, .. } = &mut other_actor {
        *actor = ir::PlayerSet::All;
    }
    for operation in [reversed, other_actor] {
        assert!(
            super::operation::lower_operation(
                &mut super::context::Lowering::default(),
                &mut scope(),
                &operation
            )
            .is_err()
        );
    }
    let mut wrong_frame = scope();
    wrong_frame.resolution = super::bindings::Resolution::Triggered;
    assert!(
        super::operation::lower_operation(
            &mut super::context::Lowering::default(),
            &mut wrong_frame,
            &original
        )
        .is_err()
    );
    let mut extra = scope();
    extra.emitter.push(Operation::ConstInt {
        out: Register::new(2, ValueType::Int),
        value: 1,
    });
    assert!(
        super::operation::lower_operation(
            &mut super::context::Lowering::default(),
            &mut extra,
            &original
        )
        .is_err()
    );
}

#[test]
fn distinct_target_requires_an_earlier_singleton_permanent() {
    let target = |slot, filter: serde_json::Value| {
        serde_json::json!({
            "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},
            "distribute":null,"filter":filter,
            "kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},
            "players":null,"slot":slot
        })
    };
    let excluded = |slot, index| {
        serde_json::json!({"kind":"Not","args":{
            "kind":"SameObject","args":{"kind":"Target","args":{"slot":slot,"index":index}}
        }})
    };
    let first = target(0, serde_json::json!({"kind":"CardType","args":"Creature"}));
    let announcement = |second| -> ir::Announcement {
        serde_json::from_value(serde_json::json!({"modes":null,"targets":[first.clone(),second]}))
            .unwrap()
    };
    let valid = announcement(target(1, excluded(0, 0)));
    let result = super::targets::lower_announcement(
        &mut super::context::Lowering::default(),
        &mut super::bindings::Scope::default(),
        &valid,
        false,
    )
    .unwrap();
    let other = vizier_content_magic::TargetRelation::OtherThanTargets { target_group: 1 };
    assert!(matches!(
        &result[1].predicate,
        crate::TargetSpecPredicate::Related { relation, inner }
            if *relation == other && **inner == crate::TargetSpecPredicate::Permanent
    ));
    for second in [target(1, excluded(1, 0)), target(1, excluded(0, 1))] {
        assert!(
            super::targets::lower_announcement(
                &mut super::context::Lowering::default(),
                &mut super::bindings::Scope::default(),
                &announcement(second),
                false
            )
            .is_err()
        );
    }
}

#[test]
fn distinct_target_accepts_a_filtered_permanent() {
    let card:crate::CardSource = serde_json::from_value(serde_json::json!({"oracle_id": "ef4b0ced-70a1-41d8-9aed-34e75f979c5f", "name": "Pit Fight", "layout": "normal", "mana_cost": "{1}{R/G}", "type_line": "Instant", "oracle_text": "Target creature you control fights another target creature. (Each deals damage equal to its power to the other.)", "keywords": ["Fight"]})).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    let card = result.unwrap();
    assert_eq!(path, crate::oracle_node::CompilePath::Node);
    let other = vizier_content_magic::TargetRelation::OtherThanTargets { target_group: 1 };
    assert!(matches!(
        &card.abilities[0].spec.targets[1].predicate,
        crate::TargetSpecPredicate::Related { relation, inner }
            if *relation == other
                && matches!(**inner, crate::TargetSpecPredicate::PermanentTypes(_))
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn named_multi_donor_operation() -> ir::Operation {
    serde_json::from_value(serde_json::json!({"kind":"MoveCounters", "args": {
        "actor":{"kind":"One","args":{"kind":"AbilityController"}},
        "amount":"AnyNumber",
        "from":{"kind":"Zone","args":{
            "scope":{"Shared":"Battlefield"},"kind":"Permanent",
            "filter":{"kind":"AllOf","args":[
                {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}},
                {"kind":"Not","args":{"kind":"SameObject","args":{"kind":"Source"}}}
            ]}
        }},
        "kind":{"PowerToughness":[1,1]},
        "to":{"kind":"One","args":{"kind":"Source"}}
    }}))
    .unwrap()
}

#[test]
fn named_multi_donor_move_compiles_printed_ability() {
    use vizier_rules::{ActionKind, CounterKind, ObjectPredicate, RegionKind, SelectorKind};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"ff6427f6-d2b1-4e33-984d-c06bd15d7c2c",
        "name":"Aetherborn Marauder", "layout":"normal", "mana_cost":"{3}{B}",
        "type_line":"Creature — Aetherborn Rogue", "power":"2", "toughness":"2",
        "oracle_text":"Flying, lifelink\nWhen this creature enters, move any number of +1/+1 counters from other permanents you control onto this creature.",
        "keywords":["Flying","Lifelink"]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = &card
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::MoveChosenCountersOfKind,
                        ..
                    }
                )
            })
        })
        .expect("named counter movement")
        .program;
    let (inputs, continuation) = program
        .operations
        .iter()
        .find_map(|op| {
            let Operation::ApplyAction {
                kind: ActionKind::MoveChosenCountersOfKind,
                inputs,
                continuation_slot,
                item_bound,
            } = op
            else {
                return None;
            };
            if *item_bound != vizier_rules::MAXIMUM_BOUNDED_ITEMS {
                return None;
            }
            Some((inputs, continuation_slot))
        })
        .unwrap();
    assert_eq!(inputs.len(), 6);
    assert!(continuation.is_some());
    assert_eq!(inputs[0].value_type, ValueType::Player);
    assert_eq!(inputs[1].value_type, ValueType::ObjectSet);
    assert_eq!(inputs[2].value_type, ValueType::Target);
    for (register, value) in [
        (inputs[3], 0),
        (inputs[4], i64::from(u32::MAX)),
        (inputs[5], CounterKind::PlusOnePlusOne.runtime_tag()),
    ] {
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ConstInt {out, value: actual} if *out == register && *actual == value)));
    }
    let (candidates, predicate, filter_inputs) = program
        .operations
        .iter()
        .find_map(|op| {
            let Operation::SelectMatching {
                out,
                objects,
                predicate,
                inputs: filter_inputs,
                ..
            } = op
            else {
                return None;
            };
            if *out != inputs[1] {
                return None;
            }
            Some((objects, predicate, filter_inputs))
        })
        .expect("filtered donor set");
    let region = program
        .operations
        .iter()
        .find_map(|op| {
            let Operation::Select {
                out,
                selector: SelectorKind::ObjectsInRegion,
                inputs,
                ..
            } = op
            else {
                return None;
            };
            if out != candidates || inputs.len() != 1 {
                return None;
            }
            Some(inputs[0])
        })
        .expect("battlefield candidates");
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ResolveRegion {out, kind: RegionKind::Battlefield, owner: None} if *out == region)));
    let ObjectPredicate::All(parts) = predicate else {
        panic!("donor filter: {predicate:?}")
    };
    assert!(parts.iter().any(|part| matches!(part,
        ObjectPredicate::ControlledBy(index) if filter_inputs[usize::from(*index)] == inputs[0])));
    assert!(parts.iter().any(|part| {
        let ObjectPredicate::Not(inner) = part else {
            return false;
        };
        let ObjectPredicate::SameObject(index) = inner.as_ref() else {
            return false;
        };
        let source = filter_inputs[usize::from(*index)];
        source.value_type == ValueType::Object && program.parameters.contains(&source)
    }));
    for capability in [
        Capability::CoreAction(ActionKind::MoveChosenCountersOfKind),
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::CounterChangeProposal,
    ] {
        assert!(
            program.required_capabilities.contains(&capability),
            "{capability:?}"
        );
    }
}

fn named_multi_donor_scope() -> super::bindings::Scope {
    super::bindings::Scope {
        resolution: super::bindings::Resolution::Triggered,
        bindings: super::bindings::Bindings::with_source(),
        ..Default::default()
    }
}

#[test]
fn named_multi_donor_move_refuses_neighboring_shapes() {
    let valid = named_multi_donor_operation();
    assert!(
        super::operation::lower_operation(
            &mut super::context::Lowering::default(),
            &mut named_multi_donor_scope(),
            &valid,
        )
        .is_ok()
    );
    let original = serde_json::to_value(valid).unwrap();
    let mutations = [
        ("actor", serde_json::json!({"kind":"All"})),
        ("amount", serde_json::json!("One")),
        ("kind", serde_json::json!({"PowerToughness":[-1,-1]})),
        (
            "to",
            serde_json::json!({"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}),
        ),
        (
            "from",
            serde_json::json!({"kind":"Zone","args":{
                "scope":{"Shared":"Battlefield"}, "kind":"Permanent",
                "filter":{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}
            }}),
        ),
    ];
    for (field, value) in mutations {
        let mut changed = original.clone();
        changed["args"][field] = value;
        let operation: ir::Operation = serde_json::from_value(changed).unwrap();
        assert!(
            super::operation::lower_operation(
                &mut super::context::Lowering::default(),
                &mut named_multi_donor_scope(),
                &operation
            )
            .is_err(),
            "{field}"
        );
    }
}

#[test]
fn untargeted_counter_division_has_one_donor_and_a_named_kind() {
    use vizier_rules::{ActionKind, CounterKind};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"2ef75cf3-30dc-4852-a6d1-1d6391fad022",
        "name":"Forgotten Ancient", "layout":"normal", "mana_cost":"{3}{G}",
        "type_line":"Creature — Elemental", "power":"0", "toughness":"3",
        "oracle_text":"Whenever a player casts a spell, you may put a +1/+1 counter on this creature.\nAt the beginning of your upkeep, you may move any number of +1/+1 counters from this creature onto other creatures.",
        "keywords":[]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 2);
    let program = &card.abilities[1].program;
    let inputs = program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::ApplyAction {
                kind: ActionKind::DistributeMovedCounters,
                inputs,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                continuation_slot: Some(_),
            } = operation
            {
                Some(inputs)
            } else {
                None
            }
        })
        .expect("division at resolution");
    assert_eq!(inputs.len(), 4);
    assert_eq!(inputs[0].value_type, ValueType::Player);
    assert_eq!(inputs[1].value_type, ValueType::ObjectSet);
    assert_eq!(inputs[2].value_type, ValueType::Object);
    // The donor is the live source. Its internal target slot is
    // validated at resolution and does not announce a recipient.
    assert!(card.abilities[1].spec.targets.is_empty());
    let donor = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::Query {
                out,
                kind: vizier_rules::QueryKind::TargetObject,
                inputs: source,
            } = op
                && *out == inputs[2]
                && let [donor] = source.as_slice()
            {
                return Some(*donor);
            }
            None
        })
        .expect("read the donor object from the source");
    assert_eq!(donor.value_type, ValueType::Target);
    assert!(program.parameters.contains(&donor));
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ValidateTarget {target, ..} if *target == donor)));
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ConstInt {out, value} if *out == inputs[3]
            && *value == CounterKind::PlusOnePlusOne.runtime_tag())));
    assert!(
        program
            .required_capabilities
            .contains(&Capability::PlayerDecision)
    );
    assert!(
        program
            .required_capabilities
            .contains(&Capability::CounterChangeProposal)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn free_division_requires_a_named_kind_controller_and_any_number() {
    let mut value = serde_json::to_value(named_multi_donor_operation()).unwrap();
    value["args"]["from"] = serde_json::json!({"kind":"One","args":{"kind":"Source"}});
    value["args"]["to"] = serde_json::json!({"kind":"Zone","args":{
        "scope":{"Shared":"Battlefield"},"kind":"Permanent",
        "filter":{"kind":"CardType","args":"Creature"}
    }});
    let lower = |value| {
        let operation: ir::Operation = serde_json::from_value(value).unwrap();
        super::operation::lower_operation(
            &mut super::context::Lowering::default(),
            &mut named_multi_donor_scope(),
            &operation,
        )
        .is_ok()
    };
    assert!(lower(value.clone()));
    for (field, other) in [
        ("actor", serde_json::json!({"kind":"All"})),
        ("amount", serde_json::json!("One")),
        ("kind", serde_json::Value::Null),
    ] {
        let mut changed = value.clone();
        changed["args"][field] = other;
        assert!(!lower(changed));
    }
}
