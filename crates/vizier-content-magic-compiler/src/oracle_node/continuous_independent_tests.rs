//! A captured rule has its own target and duration, independent of contributions.
use super::*;
use crate::oracle_node::CompilePath;

fn source(text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cb97",
        "name": "Independent Effects Witness", "layout": "normal",
        "mana_cost": "{0}", "type_line": "Instant", "oracle_text": text
    }))
    .unwrap()
}

#[test]
fn contribution_then_rule_keeps_target_and_duration() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card =
        source("Target creature gets -2/-0 until end of turn and attacks this turn if able.");
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.continuous_programs.len(), 1);
    let program = &ability.program;
    let target = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::Capture {
                capture_tag: 0,
                value,
            } = op
            {
                Some(*value)
            } else {
                None
            }
        })
        .unwrap();
    let actions: Vec<_> = program
        .operations
        .iter()
        .filter_map(|op| {
            if let Operation::ApplyAction { kind, inputs, .. } = op
                && matches!(
                    kind,
                    ActionKind::CreateContinuousEffect | ActionKind::CreateRuleEffect
                )
            {
                Some((*kind, inputs))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0].0, ActionKind::CreateContinuousEffect);
    assert_eq!(actions[1].0, ActionKind::CreateRuleEffect);
    assert_eq!(actions[1].1[1], target);
    for duration in [actions[0].1[1], actions[1].1[2]] {
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ConstDuration { out, value: DurationKind::UntilEndOfTurn } if *out == duration)));
    }
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstCapturedRule {
            value: CapturedRuleKind::AttackIfAble,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn shared_programs_rebind_every_target_and_modifier() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, count) in [
        (
            "Target creature gets +1/+1 until end of turn. Target creature gets -1/-1 until end of turn.",
            2,
        ),
        (
            "Target creature gets +1/+1 until end of turn. Target creature gets +1/+1 until end of turn. Target creature gets +1/+1 until end of turn.",
            3,
        ),
    ] {
        let card = source(text);
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = result.unwrap();
        let a = &node.abilities[0];
        assert_eq!(a.spec.targets.len(), count);
        assert_eq!(a.continuous_programs.len(), 1);
        let objects = a
            .program
            .operations
            .iter()
            .filter_map(|op| {
                if let Operation::Capture {
                    capture_tag: 0,
                    value,
                } = op
                {
                    Some(*value)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(objects, a.program.parameters[..count]);
        assert_eq!(
            a.program
                .operations
                .iter()
                .filter(|op| matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        ..
                    }
                ))
                .count(),
            count
        );
    }
}

#[test]
fn separate_pumps_snapshot_distinct_battlefield_sets() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = source(
        "Green creatures you control get +1/+1 until end of turn. Nongreen creatures you control get +1/+0 until end of turn.",
    );
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.continuous_programs.len(), 1);
    let loops: Vec<_> = ability
        .program
        .operations
        .iter()
        .filter_map(|op| {
            if let Operation::ForEach {
                collection,
                operations,
                ..
            } = op
            {
                Some((collection, operations))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(loops.len(), 2);
    assert_ne!(loops[0].0, loops[1].0);
    for (_, operations) in loops {
        assert_eq!(
            operations
                .iter()
                .filter(|op| matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        ..
                    }
                ))
                .count(),
            1
        );
        for tag in 0..=2 {
            assert!(operations.iter().any(
                |op| matches!(op, Operation::Capture { capture_tag, .. } if *capture_tag == tag)
            ));
        }
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn repeated_pump_requires_snapshot_and_cleanup_duration() {
    use oracle_ir_grammar::model::ir;
    let source = ir::ObjectRef::Source;
    let affected = ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source));
    let changes = [ir::Change::Pump {
        power: ir::Expr::Constant(1),
        toughness: ir::Expr::Constant(0),
    }];
    let mut effect = Effect {
        source: &source,
        affected: &affected,
        changes: &changes,
        duration: &ir::Duration::EndOfTurn,
        evaluation: &ir::EffectEvaluation::Snapshot,
    };
    assert!(multiple::repeatable(&effect));
    effect.evaluation = &ir::EffectEvaluation::LiveObjects;
    assert!(!multiple::repeatable(&effect));
    effect.evaluation = &ir::EffectEvaluation::Snapshot;
    effect.duration = &ir::Duration::EndOfCombat;
    assert!(!multiple::repeatable(&effect));
}

#[test]
fn repeated_pump_accepts_expression_operands_for_per_creation_capture() {
    use oracle_ir_grammar::model::ir;
    let source = ir::ObjectRef::Source;
    let target = ir::ObjectRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    };
    let affected = ir::EffectSubjects::Objects(ir::ObjectSet::One(target.clone()));
    let changes = [ir::Change::Pump {
        power: ir::Expr::Constant(4),
        toughness: ir::Expr::Multiply(
            Box::new(ir::Expr::Constant(-1)),
            Box::new(ir::Expr::Subtract(
                Box::new(ir::Expr::ObjectProperty {
                    object: target,
                    property: ir::Property::Toughness,
                    information: ir::Information::CurrentOrLastKnown,
                }),
                Box::new(ir::Expr::Constant(1)),
            )),
        ),
    }];
    let effect = Effect {
        source: &source,
        affected: &affected,
        changes: &changes,
        duration: &ir::Duration::EndOfTurn,
        evaluation: &ir::EffectEvaluation::Snapshot,
    };
    assert!(multiple::repeatable(&effect));
}

#[test]
fn control_and_haste_bind_one_target_before_untap() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = source(
        "Gain control of target creature until end of turn. Untap that creature. It gains haste until end of turn.",
    );
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    let a = &node.abilities[0];
    assert_eq!(a.continuous_programs.len(), 2);
    let ops = &a.program.operations;
    let create = ops
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    ..
                }
            )
        })
        .unwrap();
    let target = ops[..create]
        .iter()
        .find_map(|op| {
            if let Operation::Capture {
                capture_tag: 0,
                value,
            } = op
            {
                Some(*value)
            } else {
                None
            }
        })
        .unwrap();
    assert!(
        ops[create + 1..].windows(2).any(|pair| matches!(pair, [
        Operation::ConstBool {out, value: false},
        Operation::ProposeEvent {kind: vizier_rules::ProposalKind::TapState, inputs}
    ] if inputs == &[target, *out])),
        "{ops:#?}"
    );
}

#[test]
fn independent_rule_uses_its_own_announced_target() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = source(
        "Target creature gets +1/+1 until end of turn. Target creature attacks this turn if able.",
    );
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.spec.targets.len(), 2);
    let program = &ability.program;
    let captured = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::Capture {
                capture_tag: 0,
                value,
            } = op
            {
                Some(*value)
            } else {
                None
            }
        })
        .unwrap();
    let rule_target = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::ApplyAction {
                kind: ActionKind::CreateRuleEffect,
                inputs,
                ..
            } = op
            {
                Some(inputs[1])
            } else {
                None
            }
        })
        .unwrap();
    assert_ne!(captured, rule_target);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn contribution_group_preserves_value_registers_and_program_order() {
    let power = Register::new(11, ValueType::Int);
    let toughness = Register::new(13, ValueType::Int);
    let player = Register::new(17, ValueType::Player);
    let group = multiple::build(&[
        Change {
            kind: Emission::Contribution(ContributionKind::ModifyPowerToughness),
            values: vec![power, toughness],
            constants: None,
        },
        Change {
            kind: Emission::Contribution(ContributionKind::SetControllerToCapturedPlayer),
            values: vec![player],
            constants: None,
        },
    ]);
    assert_eq!(group.values, vec![(1, power), (2, toughness), (3, player)]);
    assert_eq!(group.programs.len(), 2);
    assert_eq!(group.programs[0].captures, group.captures[..3]);
    assert_eq!(
        group.programs[1].captures,
        vec![group.captures[0], group.captures[3]]
    );
    assert!(group.programs[0].operations.iter().any(|op| matches!(
        op,
        Operation::EmitContribution {
            kind: ContributionKind::ModifyPowerToughness,
            ..
        }
    )));
    assert!(group.programs[1].operations.iter().any(|op| matches!(
        op,
        Operation::EmitContribution {
            kind: ContributionKind::SetControllerToCapturedPlayer,
            ..
        }
    )));
}

#[test]
fn source_shroud_and_activator_untap_compile_to_catalog() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (id, name, mana, kind, power, toughness, keywords, text) in [
        ("6facb0f6-fa49-4ce6-9f95-15bb3ce4bcf2", "Homarid Warrior", "{4}{U}", "Creature — Homarid Warrior", "3", "3", vec![], "{U}: This creature gains shroud until end of turn and doesn't untap during your next untap step. Tap it. (A creature with shroud can't be the target of spells or abilities.)"),
        ("d1aba343-d85a-4829-bdfe-db31fcb3c320", "Deep Spawn", "{5}{U}{U}{U}", "Creature — Homarid", "6", "6", vec!["Trample"], "Trample
At the beginning of your upkeep, sacrifice this creature unless you mill two cards.
{U}: This creature gains shroud until end of turn and doesn't untap during your next untap step. Tap this creature. (A creature with shroud can't be the target of spells or abilities.)"),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": id, "name": name, "layout": "normal", "mana_cost": mana,
            "type_line": kind, "power": power, "toughness": toughness,
            "keywords": keywords, "oracle_text": text
        })).unwrap();
        let (path, compiled) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {compiled:?}");
        let card = compiled.unwrap();
        let ability = card.abilities.last().unwrap();
        assert!(matches!(
            vizier_content_magic::decode_created_replacement(&ability.program),
            Some(vizier_content_magic::CreatedReplacement::UntapDuringControllersUntapStep { .. })
        ));
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ConstDuration {
                value: DurationKind::UntilNextStep {
                    player: vizier_rules::DurationPlayer::EffectController,
                    step: vizier_rules::DurationStep::Upkeep
                },
                ..
            }
        )));
        assert!(
            ability.continuous_programs[0]
                .operations
                .iter()
                .any(|op| matches!(
                    op,
                    Operation::EmitContribution {
                        kind: ContributionKind::GrantKeyword,
                        ..
                    }
                ))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        assert!(catalog.abilities.iter().filter_map(|ability| ability.programs.resolution)
            .filter_map(|id| catalog.program(id))
            .any(|program| matches!(vizier_content_magic::decode_created_replacement(program),
                Some(vizier_content_magic::CreatedReplacement::UntapDuringControllersUntapStep { .. }))));
    }
}

#[test]
fn source_untap_requires_matching_player_and_duration() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateContinuousEffect", "args":{
            "source":{"kind":"Source"},
            "affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},
            "changes":[{"kind":"Rule","args":{"UntapStep":{"behavior":"Skip","players":{"kind":"One","args":{"kind":"AbilityController"}}}}}],
            "duration":{"DuringNextUntapStep":{"kind":"AbilityController"}},
            "evaluation":"LiveObjects"
        }
    })).unwrap();
    let ir::Operation::CreateContinuousEffect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    } = &operation
    else {
        panic!("continuous effect")
    };
    let effect = Effect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    };
    let mut scope = Scope {
        resolution: Resolution::Activated,
        source_untap: Some(super::super::bindings::SourceUntapFact::Shroud),
        ..Scope::default()
    };
    create(&mut Lowering::default(), &mut scope, &operation, &effect).unwrap();
    assert_eq!(
        scope.source_untap,
        Some(super::super::bindings::SourceUntapFact::Skip)
    );
    let wrong = ir::Duration::EndOfTurn;
    let effect = Effect {
        duration: &wrong,
        ..effect
    };
    let mut scope = Scope {
        resolution: Resolution::Activated,
        source_untap: Some(super::super::bindings::SourceUntapFact::Shroud),
        ..Scope::default()
    };
    assert!(create(&mut Lowering::default(), &mut scope, &operation, &effect).is_err());
}
