use super::super::bindings::{EventPlayer, Resolution};
use super::*;
use crate::oracle_node::CompilePath;

#[test]
fn variable_damage_normal_compile_keeps_payment_and_event_player() {
    let text = "Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, that player may pay any amount of mana. This Aura deals 2 damage to that player. Prevent X of that damage, where X is the amount of mana that player paid this way.";
    let source = super::super::tests::probe_source("Enchantment — Aura", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        super::super::tests::audit("Enchantment — Aura", text)
    );
    let card = card.unwrap();
    let ability = &card.abilities[1];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
    let payment = trigger.resolution_payment.as_ref().unwrap();
    assert!(matches!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::AnyAmount
    ));
    assert_eq!(payment.payer, crate::TriggerPlayer::ActivePlayer);
    assert!(ability.payment_alternate_program.is_some());
    assert!(
        ability
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::CheckedSubtractFloorZero { .. }))
    );
    assert_eq!(
        ability
            .program
            .parameters
            .iter()
            .map(|p| p.value_type)
            .collect::<Vec<_>>(),
        vec![ValueType::Player, ValueType::Int]
    );
    let player = ability.program.parameters[0];
    let paid = ability.program.parameters[1];
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::CheckedSubtractFloorZero { right, .. } if *right == paid)));
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::ProposeEvent { kind: ProposalKind::Damage, inputs } if inputs.first() == Some(&player))));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn variable_damage_refuses_unbound_results_and_distinct_players() {
    let payment: ir::Operation = serde_json::from_value(serde_json::json!({"kind":"PayAnyAmount","args":{"actor":{"kind":"One","args":{"kind":"EventSubject"}},"resource":"Mana"}})).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        event_player: EventPlayer::TurnPlayer,
        result: Some(0),
        ..Scope::default()
    };
    lower_operation(&mut Lowering::default(), &mut scope, &payment).unwrap();
    let damage: ir::Operation = serde_json::from_value(serde_json::json!({"kind":"DealDamage","args":{"source":{"kind":"Source"},"recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"EventSubject"}}},"amount":{"kind":"Constant","args":2},"rider":{"Prevented":{"kind":"Performed","args":1}},"preventable":true,"additional":[]}})).unwrap();
    scope.final_step = true;
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &damage).is_err());
    let mut other = damage.clone();
    if let ir::Operation::DealDamage {
        rider, recipients, ..
    } = &mut other
    {
        *rider = Some(ir::DamageRider::Prevented(ir::Expr::Performed(
            ir::ResultId(0),
        )));
        *recipients = ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    } else {
        panic!("damage operation");
    }
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &other).is_err());
    let mut unavailable = Scope {
        resolution: Resolution::Triggered,
        result: Some(0),
        ..Scope::default()
    };
    assert!(lower_operation(&mut Lowering::default(), &mut unavailable, &payment).is_err());
}

#[test]
fn even_damage_normal_compile_targets_the_selected_controller() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f002", "name":"Node Probe", "layout":"normal", "mana_cost":"{X}{R}", "type_line":"Sorcery", "oracle_text":"Node Probe deals X damage divided evenly, rounded down, among all creatures target opponent controls.", "keywords":[]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(
        ability.spec.targets[0].predicate,
        crate::TargetSpecPredicate::OpponentPlayer
    );
    assert!(
        ability
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::SelectMatching { .. }))
    );
    assert!(ability.program.operations.iter().any(|op| {
        if let Operation::If {
            then_operations, ..
        } = op
        {
            then_operations.iter().any(|inner| {
                matches!(
                    inner,
                    Operation::CheckedDivide {
                        rounding: vizier_rules::IntegerDivisionRounding::Floor,
                        ..
                    }
                )
            }) && then_operations
                .iter()
                .any(|inner| matches!(inner, Operation::Simultaneous { .. }))
        } else {
            false
        }
    }));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn even_damage_refuses_unsupported_rounding_and_unbound_controller() {
    let mut operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"DealDamage", "args":{
            "source":{"kind":"Source"}, "amount":{"kind":"AnnouncedX"},
            "recipients":{"kind":"Objects","args":{"kind":"Zone","args":{
                "scope":{"Shared":"Battlefield"}, "kind":"Permanent",
                "filter":{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}}
            }}}, "rider":{"DividedEvenly":"Down"}, "preventable":true,"additional":[]
        }
    })).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Spell,
        variable_x: true,
        final_step: true,
        ..Scope::default()
    };
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &operation).is_err());
    if let ir::Operation::DealDamage { rider, .. } = &mut operation {
        *rider = Some(ir::DamageRider::DividedEvenly(ir::Rounding::Up));
    } else {
        panic!("damage operation");
    }
    let target = scope.emitter.target(ValueType::Player);
    scope.bindings.bind_target(0, 0, target, false);
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &operation).is_err());
}

#[test]
fn fireball_even_damage_compiles_and_admits() {
    use vizier_rules::{IntegerDivisionRounding, QueryKind, SelectorKind};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"aa7714b0-2bfb-458a-8ebf-37ec2c53383e",
        "name":"Fireball", "layout":"normal", "mana_cost":"{X}{R}",
        "type_line":"Sorcery", "colors":["R"], "keywords":[],
        "oracle_text":"This spell costs {1} more to cast for each target beyond the first.\nFireball deals X damage divided evenly, rounded down, among any number of targets."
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
    let ability = &card.abilities[0];
    let target = &ability.spec.targets[0];
    assert_eq!(
        (target.minimum, target.maximum),
        (0, vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    );
    assert_eq!(target.predicate, crate::TargetSpecPredicate::Any);
    let cost = ability.spec.target_count_cost_increase.as_ref().unwrap();
    assert_eq!(cost.free_targets, 1);
    assert_eq!(cost.cost.symbols, vec![crate::ManaSymbol::Generic(1)]);
    let program = &ability.program;
    assert_eq!(
        program
            .parameters
            .iter()
            .map(|p| p.value_type)
            .collect::<Vec<_>>(),
        vec![ValueType::Ability, ValueType::Int]
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::LegalTargets,
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::TargetSetSize,
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = op
        {
            else_operations.is_empty()
                && then_operations.iter().any(|inner| {
                    matches!(
                        inner,
                        Operation::CheckedDivide {
                            rounding: IntegerDivisionRounding::Floor,
                            ..
                        }
                    )
                })
                && then_operations
                    .iter()
                    .any(|inner| matches!(inner, Operation::Simultaneous { .. }))
        } else {
            false
        }
    }));
    let program = program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(
        catalog.program(catalog.abilities[0].programs.resolution.unwrap()),
        Some(&program)
    );
}

#[test]
fn even_target_damage_requires_its_bound_group_and_rounding() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"DealDamage", "args": {"source":{"kind":"Source"},
            "recipients":{"kind":"Targets","args":0}, "amount":{"kind":"AnnouncedX"},
            "rider":{"DividedEvenly":"Down"}, "additional":[], "preventable":true}
    }))
    .unwrap();
    let lower = |op: &ir::Operation, slot| {
        let mut scope = Scope {
            resolution: Resolution::Spell,
            variable_x: true,
            ..Scope::default()
        };
        let targets = scope.emitter.parameter(ValueType::TargetSet);
        scope.bindings.mixed_targets = Some((slot, targets, vizier_rules::MAXIMUM_BOUNDED_ITEMS));
        lower_operation(&mut Lowering::default(), &mut scope, op).is_ok()
    };
    assert!(lower(&operation, 0));
    assert!(!lower(&operation, 1));
    let mut wrong = operation;
    if let ir::Operation::DealDamage { rider, .. } = &mut wrong {
        *rider = Some(ir::DamageRider::DividedEvenly(ir::Rounding::Up));
    }
    assert!(!lower(&wrong, 0));
}
