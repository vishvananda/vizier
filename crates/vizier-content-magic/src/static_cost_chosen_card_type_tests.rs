use super::*;
use vizier_rules::{Operation, Register, ValueType};

#[test]
fn chosen_card_type_cost_reduction_is_typed_and_rejects_mutations() {
    for amount in [1, 2] {
        let program = program(amount);
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        assert_eq!(
            decode(&program),
            Ok(StaticCostModifier::SpellChosenCardTypeReduction { generic: amount })
        );
    }
    assert!(decode(&program(0)).is_err());
    let mut mutated = program(1);
    let Operation::EmitRestriction { inputs, .. } = &mut mutated.operations[1] else {
        panic!("restriction");
    };
    inputs[0] = Register::new(1, ValueType::Int);
    assert!(decode(&mutated).is_err());
    assert!(decode(&super::program(2)).is_ok());
}
