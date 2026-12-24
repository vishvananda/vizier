use super::*;

#[test]
fn conjunction_refuses_unbounded_and_unsupported_nested_conditions() {
    let leaf = ir::Condition::Compare {
        left: ir::Expr::Constant(1),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::GreaterOrEqual,
            value: ir::Expr::Constant(1),
        },
    };
    let empty = ir::Program {
        instructions: Vec::new(),
    };
    for condition in [
        ir::Condition::AllOf(Vec::new()),
        ir::Condition::AllOf(vec![leaf.clone(); 9]),
        ir::Condition::AllOf(vec![ir::Condition::AllOf(vec![leaf.clone()])]),
    ] {
        assert!(
            lower_if(
                &mut Lowering::default(),
                &mut Scope::default(),
                &condition,
                &empty,
                &empty
            )
            .is_err()
        );
    }
}

#[test]
fn count_parity_preserves_the_requested_polarity() {
    let count: ir::Expr = serde_json::from_value(serde_json::json!({
        "kind":"CountObjects", "args":{"kind":"Zone", "args":{
            "kind":"Permanent", "scope":{"Shared":"Battlefield"}, "filter":{"kind":"Any"}
        }}
    }))
    .unwrap();
    for (comparison, value, expected) in [
        (ir::Comparison::SameParity, 0, IntegerComparison::Equal),
        (ir::Comparison::SameParity, 1, IntegerComparison::NotEqual),
        (
            ir::Comparison::DifferentParity,
            0,
            IntegerComparison::NotEqual,
        ),
        (ir::Comparison::DifferentParity, 1, IntegerComparison::Equal),
    ] {
        let mut scope = Scope::default();
        let test = ir::NumberTest::Compare {
            comparison,
            value: ir::Expr::Constant(value),
        };
        let result = lower_comparison(&mut Lowering::default(), &mut scope, &count, &test).unwrap();
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        assert!(program.operations.iter().any(|operation| matches!(operation,
            Operation::CompareInt { out, comparison, .. } if *out == result && *comparison == expected)));
    }
    let test = ir::NumberTest::Compare {
        comparison: ir::Comparison::SameParity,
        value: ir::Expr::Constant(2),
    };
    assert!(
        lower_comparison(
            &mut Lowering::default(),
            &mut Scope::default(),
            &count,
            &test
        )
        .is_err()
    );
}
