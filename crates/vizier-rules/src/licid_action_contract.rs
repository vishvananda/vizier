//! Magic's reversible creature-to-Aura transformation.
use crate::{ActionContract, ActionSuspension, ActionVisibility, ProgramKind, ValueType};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Target, ValueType::Int, ValueType::Int],
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 3,
        per_item_work: 1,
    }
}

#[cfg(test)]
pub(crate) fn assert_verifier_contract() {
    use crate::{ActionKind, Capability, NativeRegistry, Operation, Program, Register};
    let kind = ActionKind::ReversibleAuraForm;
    let parameters = [ValueType::Target, ValueType::Int, ValueType::Int]
        .into_iter()
        .enumerate()
        .map(|(index, value_type)| Register::new(u16::try_from(index).unwrap(), value_type))
        .collect::<Vec<_>>();
    let program = Program {
        version: crate::IR_VERSION,
        continuation_version: crate::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: parameters.clone(),
        captures: Vec::new(),
        required_capabilities: [Capability::CoreAction(kind)].into(),
        operations: vec![
            Operation::ApplyAction {
                kind,
                inputs: parameters,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let natives = NativeRegistry::default();
    crate::verify(&program, &natives).expect("typed Aura transformation");
    for index in 0..3 {
        let mut mutant = program.clone();
        mutant.parameters[index].value_type = ValueType::Object;
        let Operation::ApplyAction { inputs, .. } = &mut mutant.operations[0] else {
            unreachable!("test action");
        };
        inputs[index].value_type = ValueType::Object;
        assert!(crate::verify(&mutant, &natives).is_err(), "operand {index}");
    }
    let mut missing = program.clone();
    missing.required_capabilities.clear();
    assert!(crate::verify(&missing, &natives).is_err());
    let mut suspended = program.clone();
    let Operation::ApplyAction {
        continuation_slot, ..
    } = &mut suspended.operations[0]
    else {
        unreachable!("test action");
    };
    *continuation_slot = Some(0);
    assert!(crate::verify(&suspended, &natives).is_err());
    for program_kind in [
        ProgramKind::TriggerResolution,
        ProgramKind::ContinuousContribution,
    ] {
        let mut wrong_phase = program.clone();
        wrong_phase.kind = program_kind;
        assert!(crate::verify(&wrong_phase, &natives).is_err());
    }
}
