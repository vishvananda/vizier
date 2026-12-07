use super::*;

pub(crate) fn graveyard_program_verifies_and_decoder_refuses_mutated_contracts() {
    assert_eq!(
        RestrictionKind::SelfSpellCostReductionPerGraveyardCreature.tag(),
        129
    );
    assert_eq!(
        RestrictionKind::from_tag(129),
        Some(RestrictionKind::SelfSpellCostReductionPerGraveyardCreature)
    );
    assert_eq!(RestrictionKind::from_tag(u8::MAX), None);
    for amount in [1, 2, 4] {
        let program = cost(amount);
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        assert_eq!(
            crate::decode_static_cost_modifier(&program),
            Ok(StaticCostModifier::SelfSpellReductionPerGraveyardCreature { generic: amount })
        );
    }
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
    assert!(decode_cost(&crate::vivid::cost(1)).is_err());
}
