pub(super) fn counter_or_destroy_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let regeneration_allowed = Register::new(1, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CounterStackObject),
            Capability::CoreAction(ActionKind::DestroyObject),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CounterStackObject,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstBool {
                out: regeneration_allowed,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                inputs: vec![target, regeneration_allowed],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

/// Validates a target without applying an effect.
pub(super) fn validate_target_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::TargetValidation]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Return,
        ],
    }
}

fn counter_observed_spell_program() -> Program {
    let observed = Register::new(0, ValueType::Object);
    let stack_object = Register::new(1, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![observed],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::CounterStackObject)]),
        operations: vec![
            Operation::AsTarget { out: stack_object, input: observed },
            Operation::ApplyAction {
                kind: ActionKind::CounterStackObject,
                inputs: vec![stack_object],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
