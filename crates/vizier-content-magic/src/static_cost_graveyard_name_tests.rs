use super::*;

#[test]
fn graveyard_name_cost_reduction_accepts_only_canonical_programs() {
    for generic in [1, 2, u32::MAX] {
        let program = spell_graveyard_name_reduction_program(generic);
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        assert_eq!(
            crate::decode_static_cost_modifier(&program),
            Ok(StaticCostModifier::SpellGraveyardNameReduction { generic })
        );
        assert!(!crate::emblem_cost_modifier_supported(&program));
    }

    let mut invalid = Vec::new();
    invalid.push(spell_graveyard_name_reduction_program(0));

    for value in [-1, i64::from(u32::MAX) + 1] {
        let mut program = spell_graveyard_name_reduction_program(1);
        let Operation::ConstInt { value: amount, .. } = &mut program.operations[0] else {
            panic!("constant");
        };
        *amount = value;
        invalid.push(program);
    }

    let mut program = spell_graveyard_name_reduction_program(1);
    let Operation::EmitRestriction { inputs, .. } = &mut program.operations[1] else {
        panic!("restriction");
    };
    inputs[0] = Register::new(1, ValueType::Int);
    invalid.push(program);

    let mut program = spell_graveyard_name_reduction_program(1);
    program.required_capabilities.clear();
    invalid.push(program);

    let mut program = spell_graveyard_name_reduction_program(1);
    program.version = 0;
    invalid.push(program);

    let mut program = spell_graveyard_name_reduction_program(1);
    let Operation::ConstInt { out, .. } = &mut program.operations[0] else {
        panic!("constant");
    };
    *out = Register::new(0, ValueType::Bool);
    invalid.push(program);

    let mut program = spell_graveyard_name_reduction_program(1);
    program.parameters.push(Register::new(2, ValueType::Player));
    invalid.push(program);

    let mut program = spell_graveyard_name_reduction_program(1);
    program.kind = ProgramKind::Resolution;
    invalid.push(program);

    let mut program = spell_graveyard_name_reduction_program(1);
    program.operations.push(Operation::Return);
    invalid.push(program);

    for program in invalid {
        assert!(decode(&program).is_err());
        assert!(crate::decode_static_cost_modifier(&program).is_err());
    }
}
