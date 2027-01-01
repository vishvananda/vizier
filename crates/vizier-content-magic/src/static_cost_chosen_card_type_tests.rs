use super::*;
use vizier_rules::{Operation, Register, ValueType};

#[test]
fn chosen_color_cost_reduction_requires_one_positive_operand() {
    let kind = RestrictionKind::SpellCostReductionPerChosenColor;
    let mut program = reduction(kind, 1);
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    assert_eq!(
        crate::decode_static_cost_modifier(&program),
        Ok(StaticCostModifier::SpellChosenColorReduction { generic: 1 })
    );
    assert!(decode(&reduction(kind, 0)).is_err());
    let Operation::EmitRestriction { inputs, .. } = &mut program.operations[1] else {
        panic!("restriction");
    };
    inputs.clear();
    assert!(decode(&program).is_err());
    assert!(vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).is_err());
}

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
