use super::{ProgramEffect, RuntimeValue, tests::NoQueries};
use crate::state::{ObjectReference, TargetRef};
use vizier_core::ObjectId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison, Operation,
    Program, ProgramKind, QueryKind, Register, RulesetBuilder, ValueType,
};

pub(super) fn counter_payment_prefix_defers_the_guard_until_after_its_outcome() {
    let target = Register::new(0, ValueType::Target);
    let source = Register::new(1, ValueType::Object);
    let amount = Register::new(2, ValueType::Int);
    let flag = Register::new(3, ValueType::Bool);
    let selector = Register::new(4, ValueType::Int);
    let count = Register::new(5, ValueType::Int);
    let minimum = Register::new(6, ValueType::Int);
    let holds = Register::new(7, ValueType::Bool);
    let capabilities = std::collections::BTreeSet::from([
        Capability::StateQuery,
        Capability::CostCalculation,
        Capability::CostPayment,
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::CounterTargetUnlessControllerPays),
    ]);
    let program = Program { version: IR_VERSION, continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution, parameters: vec![target, source], captures: vec![],
        required_capabilities: capabilities.clone(), operations: vec![
            Operation::ConstInt { out: amount, value: 3 },
            Operation::ConstBool { out: flag, value: false },
            Operation::ApplyAction { kind: ActionKind::CounterTargetUnlessControllerPays, inputs: vec![target, amount, flag, flag], continuation_slot: Some(0), item_bound: 1 },
            Operation::ConstInt { out: selector, value: vizier_content_magic::CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards.runtime_tag() },
            Operation::Query { out: count, kind: QueryKind::ObjectCharacteristicCount, inputs: vec![source, selector] },
            Operation::ConstInt { out: minimum, value: 2 },
            Operation::CompareInt { out: holds, left: count, right: minimum, comparison: IntegerComparison::GreaterThanOrEqual },
            Operation::If { condition: holds, then_operations: vec![], else_operations: vec![] },
            Operation::Return,
        ] };
    let mut builder = RulesetBuilder::default();
    for capability in capabilities {
        builder.provide_capability(capability);
    }
    let ruleset = builder.freeze().unwrap();
    let report = ruleset.verify(&program).unwrap();
    let object = ObjectId::from_parts(17, 1);
    let parameters = vec![
        RuntimeValue::Target(TargetRef::Object(object)),
        RuntimeValue::Object(ObjectReference::Live(ObjectId::from_parts(18, 1))),
    ];
    assert!(crate::game::counter_unless_paid_sequence::has_tail(
        &program
    ));
    let effects = crate::game::counter_unless_paid_sequence::prefix_effects(
        &NoQueries,
        &ruleset,
        &program,
        report,
        parameters.clone(),
    )
    .unwrap();
    assert!(matches!(
        effects.as_slice(),
        [ProgramEffect::CounterTargetUnlessControllerPays { amount: 3, .. }]
    ));
    // This query provider has no count. Draining into the guard must refuse it.
    assert!(super::evaluate(&NoQueries, &ruleset, &program, parameters).is_err());
}
