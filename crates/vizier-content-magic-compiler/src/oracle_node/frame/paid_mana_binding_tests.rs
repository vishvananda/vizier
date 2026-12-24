use super::*;
use crate::oracle_node::payment_input::PaidObject;
use vizier_rules::ValueType;

#[test]
fn fixed_paid_mana_requires_a_bound_payment_and_single_production() {
    let program = ir::Program {
        instructions: vec![],
    };
    let mut scope = Scope {
        payment_input: Some(PaidObject::Casting),
        mana_productions: 1,
        ..Scope::default()
    };
    scope.paid_object = Some(scope.emitter.parameter(ValueType::Object));
    assert!(
        check_cost_bindings(
            &mut Lowering::default(),
            Frame::Spell,
            &scope,
            &[],
            &program
        )
        .is_ok()
    );
    scope.mana_productions = 2;
    assert!(
        check_cost_bindings(
            &mut Lowering::default(),
            Frame::Spell,
            &scope,
            &[],
            &program
        )
        .is_err()
    );
    scope.mana_productions = 1;
    scope.payment_input = Some(PaidObject::Activation(1));
    let activated = Frame::Activated {
        variable_x: false,
        cost_object: true,
        payment_input: scope.payment_input,
        source_stays: false,
    };
    assert!(
        check_cost_bindings(&mut Lowering::default(), activated, &scope, &[], &program).is_ok()
    );
    scope.mana_productions = 2;
    assert!(
        check_cost_bindings(&mut Lowering::default(), activated, &scope, &[], &program).is_err()
    );
}
