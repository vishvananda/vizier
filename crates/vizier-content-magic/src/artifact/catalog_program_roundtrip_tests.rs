use super::*;

pub(super) fn typed_restriction_program_round_trips() {
    let actual = Register::new(0, ValueType::Int);
    let allowed_as = Register::new(1, ValueType::Int);
    let permanent_type = Register::new(2, ValueType::Int);
    let generic = Register::new(3, ValueType::Int);
    let compared = Register::new(4, ValueType::Bool);
    let quotient = Register::new(5, ValueType::Int);
    let negated = Register::new(6, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CostCalculation]),
        operations: vec![
            Operation::ConstInt {
                out: actual,
                value: 0,
            },
            Operation::ConstInt {
                out: allowed_as,
                value: 3,
            },
            Operation::ConstInt {
                out: permanent_type,
                value: 2,
            },
            Operation::ConstInt {
                out: generic,
                value: 3,
            },
            Operation::CompareInt {
                out: compared,
                left: generic,
                right: permanent_type,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::CheckedDivide {
                out: quotient,
                dividend: generic,
                divisor: permanent_type,
                rounding: IntegerDivisionRounding::Ceiling,
            },
            Operation::CheckedNegate {
                out: negated,
                input: quotient,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::ManaSpendAs,
                inputs: vec![actual, allowed_as],
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::SpellCostIncrease,
                inputs: vec![actual, generic],
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::ActivatedAbilityCostIncrease,
                inputs: vec![actual, permanent_type, generic],
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::CounterBackedSelfPrevention,
                inputs: vec![actual],
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::LethalDamageUsesPower,
                inputs: Vec::new(),
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::RedirectUnblockedCombatDamageToSource,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded program"),
        program
    );
    decoder.finish().expect("complete program");
}
