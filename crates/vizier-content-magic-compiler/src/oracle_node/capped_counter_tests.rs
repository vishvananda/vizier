use super::super::bindings::{Bindings, Resolution};
use super::*;

fn operation() -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind":"PutCountersCapped", "args":{
            "object":{"kind":"Source"}, "kind":{"PowerToughness":[1,0]},
            "amount":{"kind":"AnnouncedX"}, "at_most":{"kind":"Constant","args":4}
        }
    }))
    .unwrap()
}

fn scope() -> Scope {
    Scope {
        bindings: Bindings::with_source(),
        variable_x: true,
        resolution: Resolution::Activated,
        final_step: true,
        ..Scope::default()
    }
}

#[test]
fn capped_counter_emits_current_total_bound_and_choice_metadata() {
    let mut scope = scope();
    put_counters_capped(&mut Lowering::default(), &mut scope, &operation()).unwrap();
    let choice = scope.number_choice.unwrap();
    assert_eq!(choice.variable, 1);
    assert_eq!(
        choice.minimum,
        crate::ResolutionNumberExpression::Constant(0)
    );
    assert_eq!(
        choice.maximum,
        crate::ResolutionNumberExpression::ActivationVariable { variable: 0 }
    );
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert_eq!(program.parameters.len(), 2);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: vizier_rules::QueryKind::ObjectCounterCount,
            ..
        }
    )));
    assert_eq!(
        program
            .operations
            .iter()
            .filter(|op| matches!(op, Operation::CheckedSubtractFloorZero { .. }))
            .count(),
        3
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            ..
        }
    )));
}

#[test]
fn capped_counter_refuses_unbound_choice_or_unsupported_operands() {
    let op = operation();
    let mut no_source = scope();
    no_source.bindings = Bindings::default();
    assert!(put_counters_capped(&mut Lowering::default(), &mut no_source, &op).is_err());
    let mut no_x = scope();
    no_x.variable_x = false;
    assert!(put_counters_capped(&mut Lowering::default(), &mut no_x, &op).is_err());
    let mut negative = op.clone();
    let ir::Operation::PutCountersCapped { at_most, .. } = &mut negative else {
        panic!()
    };
    *at_most = ir::Expr::Constant(-1);
    assert!(put_counters_capped(&mut Lowering::default(), &mut scope(), &negative).is_err());
    let mut other = op;
    let ir::Operation::PutCountersCapped { object, .. } = &mut other else {
        panic!()
    };
    *object = ir::ObjectRef::EventSubject;
    assert!(put_counters_capped(&mut Lowering::default(), &mut scope(), &other).is_err());
}
