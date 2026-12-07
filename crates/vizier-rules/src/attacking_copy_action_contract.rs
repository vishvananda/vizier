//! A bounded copy instruction chooses the defenders of the new permanents.
use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Object,
            ValueType::Definition,
            ValueType::Ability,
            ValueType::Player,
        ],
        required_capabilities: &[
            Capability::CreateTokenProposal,
            Capability::PlayerDecision,
            Capability::CandidateSelection,
            Capability::ZoneMoveProposal,
        ],
        allowed_program_kinds: &[ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::TypedContinuation,
        base_work: 4,
        per_item_work: 4,
    }
}

#[cfg(test)]
pub(crate) fn assert_verifier_contract() {
    use crate::{ActionKind, NativeRegistry, Operation, Program, Register};
    use std::collections::BTreeSet;

    let kind = ActionKind::OfferAttackingCopiesForOtherOpponents;
    let parameters = [
        ValueType::Object,
        ValueType::Definition,
        ValueType::Ability,
        ValueType::Player,
    ]
    .into_iter()
    .enumerate()
    .map(|(index, value_type)| Register::new(u16::try_from(index).unwrap(), value_type))
    .collect::<Vec<_>>();
    let program = Program {
        version: crate::IR_VERSION,
        continuation_version: crate::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: parameters.clone(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CreateTokenProposal,
            Capability::PlayerDecision,
            Capability::CandidateSelection,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(kind),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind,
                inputs: parameters,
                continuation_slot: Some(0),
                item_bound: crate::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };
    let natives = NativeRegistry::default();
    crate::verify(&program, &natives).expect("bounded attack-copy trigger");
    for (index, value_type) in [
        (1, ValueType::Object),
        (2, ValueType::Object),
        (3, ValueType::Int),
    ] {
        let mut mutant = program.clone();
        mutant.parameters[index].value_type = value_type;
        let Operation::ApplyAction { inputs, .. } = &mut mutant.operations[0] else {
            unreachable!("test action");
        };
        inputs[index].value_type = value_type;
        assert!(
            crate::verify(&mutant, &natives).is_err(),
            "wrong operand {index}"
        );
    }
    let mut spell = program;
    spell.kind = ProgramKind::Resolution;
    assert!(
        crate::verify(&spell, &natives).is_err(),
        "myriad requires a trigger"
    );
}
