use super::*;
use crate::oracle_node::CompilePath;

#[test]
fn exchange_life_compiles_with_target_payment_and_upkeep() {
    let text = "{T}, Sacrifice this artifact: Exchange life totals with target opponent. Activate only during your upkeep.";
    let source = super::super::tests::probe_source("Artifact", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        super::super::tests::audit("Artifact", text)
    );
    let card = result.unwrap();
    let ability = &card.abilities[0];
    let activation = ability.spec.activation.as_ref().unwrap();
    assert!(activation.taps_source);
    assert_eq!(
        activation.source_disposition,
        crate::ActivationSourceDisposition::Sacrifice
    );
    assert_eq!(
        activation.timing,
        crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, true)
    );
    assert_eq!(
        ability.spec.targets[0].predicate,
        crate::TargetSpecPredicate::OpponentPlayer
    );
    let program = &ability.program;
    let target = if let Operation::ValidateTarget {
        target,
        target_spec: 1,
    } = &program.operations[0]
    {
        *target
    } else {
        panic!("{program:?}")
    };
    let (inputs, bound) = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::ApplyAction {
                kind: ActionKind::ExchangeLifeTotals,
                inputs,
                item_bound,
                ..
            } = op
            {
                Some((inputs, item_bound))
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(inputs[1], target);
    assert_eq!(*bound, 2);
    assert_ne!(inputs[0], target);
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { out, value: -1 } if *out == inputs[2]))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    linked.verify(&card.abilities[0].program).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn exchange_life_refuses_an_unbound_player() {
    let operation = ir::Operation::TowardPlayer {
        action: ir::PlayerPairAction::ExchangeLife,
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        player: ir::PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        },
    };
    let mut scope = Scope {
        resolution: super::super::bindings::Resolution::Activated,
        ..Scope::default()
    };
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &operation).is_err());
    let target = scope.emitter.target(ValueType::Player);
    scope.bindings.bind_target(0, 0, target, false);
    // Any player may be selected unless the announcement restricts the target.
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &operation).is_ok());
    // The engine exchanges totals in a triggered resolution also.
    scope.resolution = super::super::bindings::Resolution::Triggered;
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &operation).is_ok());
    let other = ir::Operation::TowardPlayer {
        action: ir::PlayerPairAction::ControlNextCombat,
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        player: ir::PlayerRef::AbilityController,
    };
    scope.resolution = super::super::bindings::Resolution::Activated;
    assert!(lower_operation(&mut Lowering::default(), &mut scope, &other).is_err());
}

#[test]
fn exchange_life_indices_and_difference_reach_the_action() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (source, count, cap) in [
        (
            serde_json::json!({"oracle_id":"b48befc5-a9f2-4a64-a16d-c883b034ea9c","name":"Soul Conduit","layout":"normal","type_line":"Artifact","mana_cost":"{6}","oracle_text":"{6}, {T}: Two target players exchange life totals."}),
            2,
            -1,
        ),
        (
            serde_json::json!({"oracle_id":"5554d422-6513-4c7e-866d-9d5f0403fc80","name":"Psychic Transfer","layout":"normal","type_line":"Sorcery","mana_cost":"{4}{U}","oracle_text":"If the difference between your life total and target player's life total is 5 or less, exchange life totals with that player."}),
            1,
            5,
        ),
    ] {
        let source = serde_json::from_value(source).unwrap();
        let (path, result) = grammar.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            grammar.audit_nodes(&source)
        );
        let card = result.unwrap();
        let ability = &card.abilities[0];
        let [group] = ability.spec.targets.as_slice() else {
            panic!("one target group required")
        };
        assert!(group.distinct);
        assert_eq!(group.predicate, crate::TargetSpecPredicate::Player);
        assert_eq!((group.minimum, group.maximum), (count, count));
        let program = &ability.program;
        let [first, second] = program.parameters.as_slice() else {
            panic!("{program:?}")
        };
        let (checks, effect) = program.operations.split_at(usize::from(count));
        for (index, op) in checks.iter().enumerate() {
            assert!(
                matches!(op,Operation::ValidateTarget{target,target_spec:1} if *target==program.parameters[index])
            );
        }
        let (lhs, rhs) = if count == 1 {
            (*second, *first)
        } else {
            (*first, *second)
        };
        assert!(
            matches!(effect,[
            Operation::ConstInt{value,out},
            Operation::ApplyAction{kind:ActionKind::ExchangeLifeTotals,inputs,item_bound:2,..},
            Operation::Return
        ] if *value==cap && inputs.as_slice()==[lhs,rhs,*out]),
            "{program:?}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
