use super::*;

#[test]
fn shared_numeric_lowering_keeps_magic_register_order_and_early_refusal() {
    let chosen = Register::new(0, ValueType::Int);
    let mut next = 1;
    let mut operations = Vec::new();
    let mut parameters = Vec::new();
    let expression = NumberExpr::Add(
        Box::new(NumberExpr::Add(
            Box::new(NumberExpr::Constant(2)),
            Box::new(NumberExpr::Variable(NumberVariable::ChosenX)),
        )),
        Box::new(NumberExpr::Variable(NumberVariable::ChosenX)),
    );
    let result = number_expression_register(
        &expression,
        chosen,
        &mut next,
        &mut operations,
        &mut parameters,
    );
    let constant = Register::new(1, ValueType::Int);
    let sum = Register::new(2, ValueType::Int);
    let total = Register::new(3, ValueType::Int);
    assert_eq!(result, Some(total));
    assert_eq!(next, 4);
    assert_eq!(parameters, [chosen]);
    assert_eq!(
        operations,
        [
            Operation::ConstInt {
                out: constant,
                value: 2
            },
            Operation::CheckedAdd {
                out: sum,
                left: constant,
                right: chosen
            },
            Operation::CheckedAdd {
                out: total,
                left: sum,
                right: chosen
            },
        ]
    );
    let before = (next, operations.clone(), parameters.clone());
    for refused in [
        NumberExpr::Subtract(
            Box::new(NumberExpr::Constant(7)),
            Box::new(NumberExpr::Variable(NumberVariable::ChosenX)),
        ),
        NumberExpr::Variable(NumberVariable::ControllerSpeed),
        NumberExpr::Extension(NumberQuery::ControllerCommanderColorCount),
    ] {
        assert_eq!(
            number_expression_register(
                &refused,
                chosen,
                &mut next,
                &mut operations,
                &mut parameters
            ),
            None
        );
        assert_eq!(
            (next, &operations, &parameters),
            (before.0, &before.1, &before.2)
        );
    }
}
