use super::*;

pub(crate) fn vivid_programs_verify_and_cost_decoder_refuses_mutated_contracts() {
    for program in [mana(), draw(), cost(1), cost(2)] {
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    }
    assert_eq!(
        decode_cost(&cost(2)),
        Ok(StaticCostModifier::SelfSpellReductionPerControlledColor { generic: 2 })
    );
    assert!(decode_cost(&cost(0)).is_err());
    let mut mutated = cost(1);
    let Operation::EmitRestriction { inputs, .. } = &mut mutated.operations[1] else {
        panic!("restriction");
    };
    inputs[0] = Register::new(1, ValueType::Int);
    assert!(decode_cost(&mutated).is_err());
    let mut mutated = cost(1);
    mutated.required_capabilities.clear();
    assert!(decode_cost(&mutated).is_err());
    assert!(decode_cost(&draw()).is_err());
}
