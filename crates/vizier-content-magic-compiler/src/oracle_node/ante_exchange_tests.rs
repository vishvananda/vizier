use super::CompilePath;
use vizier_rules::{ActionKind, Operation, ProposalKind, RegionKind, SelectorKind};

#[test]
fn ante_exchange_normal_program_and_catalog() {
    let source = super::tests::probe_source(
        "Sorcery",
        "Remove this card from your deck before playing if you're not playing for ante.\nYou own target card in the ante. Exchange that card with the top card of your library.",
    );
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(
        card.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::AnteCard
    );
    let program = &card.abilities[0].program;
    assert!(matches!(program.operations.as_slice(), [
        Operation::ValidateTarget { target_spec: 1, .. },
        Operation::ApplyAction { kind: ActionKind::ChangeObjectOwner, .. },
        Operation::ResolveRegion { kind: RegionKind::Ante, .. },
        Operation::ResolveRegion { kind: RegionKind::Library, .. },
        Operation::ConstInt { value: 1, .. },
        Operation::Select { selector: SelectorKind::TopObjectsInRegion, maximum: 1, .. },
        Operation::Simultaneous { maximum: 2, operations },
        Operation::Return,
    ] if matches!(operations.as_slice(), [
        Operation::ProposeEvent { kind: ProposalKind::ZoneMove, .. },
        Operation::ForEach { maximum: 1, .. },
    ])));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn ante_exchange_refuses_unbound_target_and_other_library() {
    use oracle_ir_grammar::model::ir;
    use vizier_rules::ValueType;
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"Exchange","args":{"kind":"Ante","until":null,
            "first":{"kind":"Object","args":{"kind":"Target","args":{"slot":0,"index":0}}},
            "second":{"kind":"Objects","args":{"kind":"Take","args":{
                "objects":{"kind":"Zone","args":{"kind":"Card","filter":{"kind":"Any"},
                    "scope":{"Players":{"zone":"Library","players":{"kind":"One","args":{"kind":"AbilityController"}}}}}},
                "count":{"kind":"Constant","args":1},"from":"Top"}}}}
    })).unwrap();
    let mut scope = super::bindings::Scope::default();
    assert!(
        super::operation::lower_operation(
            &mut super::context::Lowering::default(),
            &mut scope,
            &operation
        )
        .is_err()
    );
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, false);
    scope.bindings.ante_targets.insert(target);
    let mut other = operation.clone();
    if let ir::Operation::Exchange { second, .. } = &mut other {
        if let ir::Operand::Objects(ir::ObjectSet::Take { objects, .. }) = second.as_mut() {
            if let ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players { players, .. },
                ..
            } = objects.as_mut()
            {
                *players = ir::PlayerSet::One(ir::PlayerRef::Active);
            } else {
                panic!("library expected");
            }
        } else {
            panic!("top selection expected");
        }
    } else {
        panic!("exchange expected");
    }
    assert!(
        super::operation::lower_operation(
            &mut super::context::Lowering::default(),
            &mut scope,
            &other
        )
        .is_err()
    );
}
