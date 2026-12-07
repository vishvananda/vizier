use super::*;

fn damage_and_gain() -> Program {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let amount = Register::new(2, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, player, amount],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::default(),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn decodes_chosen_x_damage_and_controller_gain() {
    super::source_power::tests::decodes_damage_sources_power_as_star();
    super::source_power::tests::does_not_decode_a_different_objects_power_as_source_power();
    super::duration_attached::tests::reads_duration_inputs_from_an_attached_effect_action();
    let program = damage_and_gain();
    let decoder = ProgramDecoder::new(&program).expect("decoder");
    assert_eq!(
        decoder
            .targeted_damage_and_controller_life_gain()
            .expect("damage and gain"),
        (
            NumberExpr::Variable(NumberVariable::ChosenX),
            NumberExpr::Variable(NumberVariable::ChosenX),
        )
    );
}

pub(crate) fn rejects_unbound_amount_and_wrong_life_recipient() {
    let mut program = damage_and_gain();
    program.parameters.pop();
    assert!(
        ProgramDecoder::new(&program)
            .unwrap()
            .targeted_damage_and_controller_life_gain()
            .is_err()
    );
    let mut program = damage_and_gain();
    if let Operation::ProposeEvent { inputs, .. } = &mut program.operations[2] {
        inputs[0] = program.parameters[0];
    }
    assert!(
        ProgramDecoder::new(&program)
            .unwrap()
            .targeted_damage_and_controller_life_gain()
            .is_err()
    );
    let mut program = damage_and_gain();
    program.parameters.push(Register::new(3, ValueType::Int));
    assert!(
        ProgramDecoder::new(&program)
            .unwrap()
            .targeted_damage_and_controller_life_gain()
            .is_err()
    );
}
