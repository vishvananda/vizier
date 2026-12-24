use super::CompilePath;
use vizier_rules::{ActionKind, Capability, Operation};

#[test]
fn remove_all_counters_activation_matches_existing_program() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000e922", "name":"Counter Removal Artifact",
        "layout":"normal", "mana_cost":"{1}", "type_line":"Artifact", "keywords":[],
        "oracle_text":"{T}, Sacrifice this artifact: Remove all counters from target permanent.",
    }))
    .unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    assert!(
        node.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::RemoveAllCountersFromObject,
                    ..
                }
            ))
    );
    assert_eq!(node.abilities[0].spec.targets.len(), 1);
}

#[test]
fn named_source_counters_are_counted_at_resolution() {
    use super::{
        bindings::{Bindings, Scope},
        context::Lowering,
    };
    use oracle_ir_grammar::model::ir;
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"RemoveCounters", "args":{"removals":[{
            "player":{"kind":"AbilityController"},
            "recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}},
            "kind":{"Named":"TideCounter"}, "amount":"All", "selection":null
        }]}
    }))
    .unwrap();
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation).unwrap();
    let program = scope
        .emitter
        .finish(vizier_rules::ProgramKind::TriggerResolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: vizier_rules::QueryKind::ObjectCounterCount,
            ..
        }
    )));
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::CheckedNegate { .. }))
    );
    assert!(
        super::operation::lower_operation(
            &mut Lowering::default(),
            &mut Scope::default(),
            &operation
        )
        .is_err()
    );
}

#[test]
fn state_counter_trigger_normal_compile_keeps_observation_and_live_query() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = super::tests::probe_source(
        "Creature — Homarid",
        "Whenever there are four or more tide counters on this creature, remove all tide counters from it.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = catalog.ability(catalog.faces[0].abilities[0]).unwrap();
    let trigger = ability.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::StateTrigger);
    assert!(trigger.observation_condition.is_some());
    let program = catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: vizier_rules::QueryKind::ObjectCounterCount,
            ..
        }
    )));
}

#[test]
fn source_counter_state_trigger_requires_battlefield_activity() {
    use super::{context::Lowering, trigger};
    use oracle_ir_grammar::model::ir;
    let event: ir::EventSpec = serde_json::from_value(serde_json::json!({"State":{"condition":{
        "kind":"ObjectMatches", "args":{"object":{"kind":"Source"},"filter":{
            "kind":"Counters","args":{"kind":{"Named":"TideCounter"},"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":4}}
        }}
    }}})).unwrap();
    let mut lowering = Lowering::default();
    let observed = trigger::lower_event(&mut lowering, &event).unwrap();
    assert_eq!(observed.spec.event, crate::TriggerEventKind::StateTrigger);
    assert!(matches!(
        observed.spec.observation_condition,
        Some(crate::TriggerObservationCondition::PermanentSet(
            crate::EffectCondition::SourceCounterCountAtLeast {
                counter: crate::CounterKind::Tide,
                count: 4
            }
        ))
    ));
    lowering.zones = Some(vec![crate::AbilityZone::Graveyard]);
    assert!(trigger::lower_event(&mut lowering, &event).is_err());
}

#[test]
fn all_counters_from_one_target_uses_the_existing_action() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Remove all counters from target permanent.",
        "Remove all counters from target permanent. You gain 1 life.",
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000e921", "name":"Counter Removal Probe",
            "layout":"normal", "mana_cost":"{1}", "type_line":"Instant", "keywords":[],
            "oracle_text":text,
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}");
        let card = result.unwrap();
        let program = &card.abilities[0].program;
        assert!(
            program
                .required_capabilities
                .contains(&Capability::CoreAction(
                    ActionKind::RemoveAllCountersFromObject
                ))
        );
        assert!(
            program
                .required_capabilities
                .contains(&Capability::CounterChangeProposal)
        );
        assert_eq!(
            program
                .operations
                .iter()
                .filter(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::RemoveAllCountersFromObject,
                        ..
                    }
                ))
                .count(),
            1
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn all_counter_removal_requires_a_permanent_target_and_no_selection() {
    use super::{bindings::Scope, context::Lowering};
    use oracle_ir_grammar::model::ir;
    let target = ir::ObjectRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    };
    let removal = ir::CounterRemoval {
        player: ir::PlayerRef::AbilityController,
        recipients: ir::Recipients::Objects(ir::ObjectSet::One(target)),
        kind: None,
        amount: ir::CounterAmount::All,
        selection: None,
    };
    let operation = |removals| ir::Operation::RemoveCounters { removals };
    for op in [
        operation(vec![]),
        operation(vec![removal.clone(), removal.clone()]),
    ] {
        assert!(
            super::operation::lower_operation(&mut Lowering::default(), &mut Scope::default(), &op)
                .is_err()
        );
    }
    let mut named = removal.clone();
    named.kind = Some(oracle_ir::counter::CounterKind::PowerToughness(1, 1));
    let mut counted = removal.clone();
    counted.amount = ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(1)));
    for op in [operation(vec![named]), operation(vec![counted])] {
        assert!(
            super::operation::lower_operation(&mut Lowering::default(), &mut Scope::default(), &op)
                .is_err()
        );
    }
    let op = operation(vec![removal]);
    let mut scope = Scope::default();
    scope.bindings.bind_target(
        0,
        0,
        vizier_rules::Register::new(0, vizier_rules::ValueType::Target),
        false,
    );
    assert!(super::operation::lower_operation(&mut Lowering::default(), &mut scope, &op).is_err());
    let mut scope = Scope::default();
    scope.bindings.bind_target(
        0,
        0,
        vizier_rules::Register::new(0, vizier_rules::ValueType::Target),
        true,
    );
    // Each announced target is validated by itself, so a second one does not
    // change what this instruction reads.
    scope.bindings.bind_target(
        1,
        0,
        vizier_rules::Register::new(1, vizier_rules::ValueType::Target),
        true,
    );
    super::operation::lower_operation(&mut Lowering::default(), &mut scope, &op).unwrap();
}

#[test]
fn all_counters_from_bound_attachment_use_current_or_last_known_host() {
    use super::{
        bindings::{Bindings, Scope},
        context::Lowering,
    };
    use oracle_ir_grammar::model::ir;
    let operation = ir::Operation::RemoveCounters {
        removals: vec![ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(
                ir::ObjectRef::AttachedToCurrentOrLastKnown(Box::new(ir::ObjectRef::Source)),
            )),
            kind: None,
            amount: ir::CounterAmount::All,
            selection: None,
        }],
    };
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation).unwrap();
    let program = scope
        .emitter
        .finish(vizier_rules::ProgramKind::TriggerResolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: vizier_rules::QueryKind::AttachedObject,
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::RemoveAllCountersFromObject,
            ..
        }
    )));
    assert!(
        super::operation::lower_operation(
            &mut Lowering::default(),
            &mut Scope::default(),
            &operation
        )
        .is_err()
    );
}

#[test]
fn named_counter_removal_reads_live_count_and_marks_a_later_read() {
    use super::{bindings::Scope, context::Lowering};
    use oracle_ir_grammar::model::ir;
    let operation = ir::Operation::RemoveCounters {
        removals: vec![ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            })),
            kind: Some(oracle_ir::counter::CounterKind::PowerToughness(-1, -1)),
            amount: ir::CounterAmount::All,
            selection: None,
        }],
    };
    let mut scope = Scope::default();
    scope.bindings.bind_target(
        0,
        0,
        vizier_rules::Register::new(0, vizier_rules::ValueType::Target),
        true,
    );
    super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation).unwrap();
    let program = scope
        .emitter
        .clone()
        .finish(vizier_rules::ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: vizier_rules::QueryKind::ObjectCounterCount,
            ..
        }
    )));
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::CheckedNegate { .. }))
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CounterChange,
            ..
        }
    )));
    assert!(!scope.counts_after_change);
    super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation).unwrap();
    assert!(scope.counts_after_change);
}

#[test]
fn named_counter_removal_spell_has_node_program_and_display() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "Target creature you control gains hexproof until end of turn. Remove all -1/-1 counters from it.";
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"143d3fcf-2152-4911-b95a-d23b91662f33", "name":"Hapatra's Mark",
        "layout":"normal", "mana_cost":"{G}", "type_line":"Instant", "keywords":[],
        "oracle_text": text,
    }))
    .unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::Query {
                    kind: vizier_rules::QueryKind::ObjectCounterCount,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn upkeep_counter_threshold_normal_path_reads_after_placement() {
    use vizier_rules::{IntegerComparison, ProposalKind, QueryKind};
    let source = super::tests::probe_source(
        "Enchantment",
        "At the beginning of your upkeep, put a hunger counter on this enchantment. Then destroy this enchantment if it has five or more hunger counters on it.\nIf you would begin your draw step, you may skip that step instead. If you do, you gain 2 life.\nWhen you draw a card, destroy this enchantment.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let program = catalog
        .abilities
        .iter()
        .filter_map(|ability| {
            ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id))
        })
        .find(|program| {
            program.operations.windows(2).any(|ops| {
                matches!(
                    ops,
                    [
                        Operation::ProposeEvent {
                            kind: ProposalKind::CounterChange,
                            ..
                        },
                        Operation::Query {
                            kind: QueryKind::ObjectCounterCount,
                            ..
                        }
                    ]
                )
            })
        })
        .expect("counter placement followed by live count");
    let (placed, queried) = program
        .operations
        .windows(2)
        .find_map(|ops| {
            if let [
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs: placed,
                },
                Operation::Query {
                    kind: QueryKind::ObjectCounterCount,
                    inputs: queried,
                    ..
                },
            ] = ops
            {
                Some((placed, queried))
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(&placed[..2], queried.as_slice());
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ConstInt { out, value } if *out == placed[1] && *value == crate::CounterKind::Hunger.runtime_tag()
    )));
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 5, .. }))
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::CompareInt {
            comparison: IntegerComparison::GreaterThanOrEqual,
            ..
        }
    )));
    assert!(program.operations.iter().any(
        |op| matches!(op, Operation::If { then_operations, else_operations, .. }
            if else_operations.is_empty() && then_operations.iter().any(|nested| matches!(nested,
                Operation::ApplyAction { kind: ActionKind::DestroyObject, .. }))
        )
    ));
}

#[test]
fn source_counter_guard_requires_matching_placement() {
    use super::{
        bindings::{Bindings, Scope},
        context::Lowering,
    };
    use oracle_ir_grammar::model::ir;
    let condition: ir::Condition = serde_json::from_value(serde_json::json!({
        "kind":"ObjectMatches", "args":{"object":{"kind":"Source"},"filter":{
            "kind":"Counters", "args":{"kind":{"Named":"HungerCounter"},
            "comparison":"GreaterOrEqual","value":{"kind":"Constant","args":5}}
        }}
    }))
    .unwrap();
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        final_step: true,
        ..Scope::default()
    };
    assert!(
        super::flow::lower_condition(&mut Lowering::default(), &mut scope, &condition).is_err()
    );
}

#[test]
fn source_counter_removal_zero_sacrifice_normal_compilation() {
    let source = super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant land you control\nSacrifice a Thrull: Put three time counters on this Aura.\nAt the beginning of your upkeep, remove a time counter from this Aura. If there are no time counters on this Aura, sacrifice it.\nTap enchanted land: Attacking creatures you control get +2/-1 until end of turn. Activate only if enchanted land is untapped.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let expected = crate::compiler_source_counters::counter_removal_then_sacrifice_program(
        crate::CounterKind::Time,
    );
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.program == expected)
        .unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let program = catalog
        .abilities
        .iter()
        .filter_map(|ability| ability.programs.resolution)
        .filter_map(|id| catalog.program(id))
        .find(|program| **program == expected)
        .unwrap();
    assert!(matches!(program.operations.as_slice(), [
        Operation::ConstInt { out: counter, value },
        Operation::ConstInt { out: amount, value: -1 },
        Operation::ProposeEvent { kind: vizier_rules::ProposalKind::CounterChange, inputs },
        Operation::Query { out: count, kind: vizier_rules::QueryKind::ObjectCounterCount, inputs: query },
        Operation::ConstInt { out: one, value: 1 },
        Operation::CompareInt { out: remains, left, right, comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual },
        Operation::If { condition, then_operations, else_operations },
        Operation::Return,
    ] if *value == crate::CounterKind::Time.runtime_tag()
        && inputs.as_slice() == [program.parameters[0], *counter, *amount]
        && query.as_slice() == [program.parameters[0], *counter]
        && left == count && right == one && condition == remains && then_operations.is_empty()
        && matches!(else_operations.as_slice(), [Operation::ApplyAction { kind: ActionKind::SacrificeObject, inputs, .. }] if inputs.as_slice() == [program.parameters[0]])
    ));
}

#[test]
fn source_counter_removal_refuses_mismatched_guard() {
    use super::bindings::{Bindings, Extent, Resolution, Scope};
    use oracle_ir_grammar::model::ir;
    let program: ir::Program = serde_json::from_value(serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"RemoveCounters","args":{"removals":[{"amount":{"Count":{"Exactly":{"kind":"Constant","args":1}}},"kind":{"Named":"TimeCounter"},"player":{"kind":"AbilityController"},"recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}},"selection":null}]}}}},
        {"kind":"If","args":{"condition":{"kind":"ObjectMatches","args":{"object":{"kind":"Source"},"filter":{"kind":"Counters","args":{"comparison":"Equal","kind":{"Named":"AgeCounter"},"value":{"kind":"Constant","args":0}}}}},"otherwise":{"instructions":[]},"then":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"Sacrifice","args":{"choose":null,"objects":{"kind":"One","args":{"kind":"Source"}},"players":{"kind":"One","args":{"kind":"AbilityController"}}}}}}]}}}
    ]})).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        extent: Extent::Whole,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(
        super::body::lower_program(
            &mut super::context::Lowering::default(),
            &mut scope,
            &program
        )
        .is_err()
    );
}

#[test]
fn orcish_mine_node_binds_source_and_attached_controller() {
    use crate::{CounterKind, TriggerEventKind, TriggerSubject};
    use vizier_rules::{CaptureKind, ProposalKind, QueryKind};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"a6bfa03e-6317-4550-960b-fbd2a30e521f", "name":"Orcish Mine",
        "layout":"normal", "mana_cost":"{1}{R}{R}", "type_line":"Enchantment — Aura",
        "oracle_text":"Enchant land\nThis Aura enters with three ore counters on it.\nAt the beginning of your upkeep and whenever enchanted land becomes tapped, remove an ore counter from this Aura.\nWhen the last ore counter is removed from this Aura, destroy enchanted land and this Aura deals 2 damage to that land's controller.",
        "keywords":["Enchant"]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let last = catalog
        .abilities
        .iter()
        .find(|a| {
            a.trigger
                .as_ref()
                .is_some_and(|t| t.event == TriggerEventKind::LastCounterRemoved(CounterKind::Ore))
        })
        .unwrap();
    assert_eq!(
        last.trigger.as_ref().unwrap().subject,
        TriggerSubject::Source
    );
    let program = catalog.program(last.programs.resolution.unwrap()).unwrap();
    assert_eq!(
        vizier_content_magic::attached_destroy_damage_program::decode(program, false),
        Some(2)
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::Controller,
            ..
        }
    )));
    let tap = catalog
        .abilities
        .iter()
        .find(|a| {
            a.trigger.as_ref().is_some_and(|t| {
                t.event == TriggerEventKind::PermanentTapped
                    && t.subject == TriggerSubject::AttachedObject
            })
        })
        .unwrap();
    let upkeep = catalog
        .abilities
        .iter()
        .find(|a| {
            a.trigger
                .as_ref()
                .is_some_and(|t| t.event == TriggerEventKind::StepOrPhase)
        })
        .unwrap();
    let tapped = catalog.program(tap.programs.resolution.unwrap()).unwrap();
    let stepped = catalog
        .program(upkeep.programs.resolution.unwrap())
        .unwrap();
    assert_eq!(tapped, stepped);
    assert!(
        tapped
            .captures
            .iter()
            .any(|c| c.tag == 0 && c.kind == CaptureKind::SourceAtCreation)
    );
    assert!(tapped.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            ..
        }
    )));
}

#[test]
fn last_counter_event_refuses_other_subjects_and_actors() {
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"Counters":{"change":"LastRemoved", "kind":{"Named":"OreCounter"}, "objects":{"kind":"SameObject","args":{"kind":"Source"}}, "by":null}});
    let event: ir::EventSpec = serde_json::from_value(base.clone()).unwrap();
    let trigger =
        super::trigger::lower_event(&mut super::context::Lowering::default(), &event).unwrap();
    assert_eq!(
        trigger.spec.event,
        crate::TriggerEventKind::LastCounterRemoved(crate::CounterKind::Ore)
    );
    // Each removal is another event than the removal of the last counter.
    let mut removed = base.clone();
    removed["Counters"]["change"] = serde_json::json!("Removed");
    let event: ir::EventSpec = serde_json::from_value(removed.clone()).unwrap();
    let trigger =
        super::trigger::lower_event(&mut super::context::Lowering::default(), &event).unwrap();
    assert_eq!(
        trigger.spec.event,
        crate::TriggerEventKind::CounterRemoved(crate::CounterKind::Ore)
    );
    removed["Counters"]["kind"] = serde_json::Value::Null;
    let every_kind = removed;
    let mut refused = vec![every_kind];
    for (pointer, value) in [
        (
            "/Counters/objects/args/kind",
            serde_json::json!("EventSubject"),
        ),
        (
            "/Counters/by",
            serde_json::json!({"kind":"One","args":{"kind":"AbilityController"}}),
        ),
        ("/Counters/kind", serde_json::Value::Null),
    ] {
        let mut changed = base.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        refused.push(changed);
    }
    for changed in refused {
        let event: ir::EventSpec = serde_json::from_value(changed.clone()).unwrap();
        assert!(
            super::trigger::lower_event(&mut super::context::Lowering::default(), &event).is_err(),
            "{changed}"
        );
    }
}

#[test]
fn giant_shark_node_combat_history_and_continuous_effect() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"44a10a63-be9c-4f1d-aad6-b5337112bda5", "name":"Giant Shark", "layout":"normal",
        "mana_cost":"{5}{U}", "type_line":"Creature — Shark", "power":"4", "toughness":"4", "keywords":[],
        "oracle_text":"This creature can't attack unless defending player controls an Island.\nWhenever this creature blocks or becomes blocked by a creature that has been dealt damage this turn, this creature gets +2/+0 and gains trample until end of turn.\nWhen you control no Islands, sacrifice this creature."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let combat = catalog
        .abilities
        .iter()
        .find(|ability| {
            ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == crate::TriggerEventKind::CombatBlock)
        })
        .unwrap();
    let trigger = combat.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, crate::TriggerSubject::Any);
    assert_eq!(
        trigger.object_filter,
        Some(vizier_content_magic::TargetPredicate::CreatureDealtDamageThisTurn)
    );
    assert_eq!(combat.programs.continuous.len(), 2);
    let programs: Vec<_> = combat
        .programs
        .continuous
        .iter()
        .map(|id| {
            vizier_content_magic::decode_static_operation(catalog.program(*id).unwrap()).unwrap()
        })
        .collect();
    assert!(programs.iter().any(|p| matches!(
        p,
        vizier_content_magic::StaticOperation::ModifyCapturedPowerToughness { .. }
    )));
    assert!(programs.iter().any(|p| matches!(
        p,
        vizier_content_magic::StaticOperation::GrantCapturedKeyword { .. }
    )));
}

#[test]
fn damaged_combat_counterpart_requires_same_turn_any_damage() {
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"AllOf","args":[
        {"kind":"CardType","args":"Creature"},
        {"kind":"Condition","args":{"kind":"Compare","args":{
            "left":{"kind":"EventHistory","args":{"event":{"Damage":{
                "grouping":"SourceRecipient","kind":"Any","recipients":{"Objects":{"kind":"SameObject","args":{"kind":"Candidate"}}},"source_kind":"Any","sources":{"kind":"Any"},"subject":"Recipient"
            }},"measure":"Occurrences","window":"ThisTurn"}},
            "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}
        }}}
    ]});
    let filter: ir::ObjectFilter = serde_json::from_value(base.clone()).unwrap();
    assert_eq!(
        super::event_pair::counterpart(&filter),
        Some(crate::TargetSpecPredicate::CreatureDealtDamageThisTurn)
    );
    for (pointer, value) in [
        (
            "/args/1/args/args/left/args/window",
            serde_json::json!("ThisCombat"),
        ),
        (
            "/args/1/args/args/left/args/event/Damage/kind",
            serde_json::json!("Combat"),
        ),
        (
            "/args/1/args/args/left/args/event/Damage/recipients/Objects/args/kind",
            serde_json::json!("Source"),
        ),
        (
            "/args/1/args/args/test/args/value/args",
            serde_json::json!(2),
        ),
    ] {
        let mut changed = base.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        let filter: ir::ObjectFilter = serde_json::from_value(changed).unwrap();
        assert!(
            super::event_pair::counterpart(&filter).is_none(),
            "{pointer}"
        );
    }
}
