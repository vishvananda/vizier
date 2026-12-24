fn linked_conditional_destroy_program(destroy_when_attacked: bool) -> Program {
    let subject = Register::new(0, ValueType::Object);
    let attacked = Register::new(1, ValueType::Bool);
    let target = Register::new(2, ValueType::Target);
    let regeneration_allowed = Register::new(3, ValueType::Bool);
    let destroy = vec![
        Operation::AsTarget {
            out: target,
            input: subject,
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
    ];
    let (then_operations, else_operations) = if destroy_when_attacked {
        (destroy, Vec::new())
    } else {
        (Vec::new(), destroy)
    };
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::DestroyObject),
        ]),
        operations: vec![
            Operation::Query {
                out: attacked,
                kind: QueryKind::ObjectAttackedThisTurn,
                inputs: vec![subject],
            },
            Operation::If {
                condition: attacked,
                then_operations,
                else_operations,
            },
            Operation::Return,
        ],
    }
}

fn linked_sacrifice_program() -> Program {
    let subject = Register::new(0, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::SacrificeObject,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                inputs: vec![subject],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn linked_controlled_sacrifice_program() -> Program {
    let subject = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let candidates = Register::new(2, ValueType::ObjectSet);
    let selection = Register::new(3, ValueType::ObjectSet);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::BatchSacrifice),
        ]),
        operations: vec![
            Operation::AsObjectSet {
                out: candidates,
                input: subject,
            },
            Operation::Select {
                out: selection,
                selector: vizier_rules::SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![candidates, controller],
                maximum: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::BatchSacrifice,
                inputs: vec![selection],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn linked_sacrifice_both_program() -> Program {
    let first = Register::new(0, ValueType::Object);
    let second = Register::new(1, ValueType::Object);
    let controller = Register::new(2, ValueType::Player);
    let candidates = Register::new(3, ValueType::ObjectSet);
    let selection = Register::new(4, ValueType::ObjectSet);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![first, second, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::BatchSacrifice),
        ]),
        operations: vec![
            Operation::Select {
                out: candidates,
                selector: vizier_rules::SelectorKind::ObjectsFromPair,
                inputs: vec![first, second],
                maximum: 2,
            },
            Operation::Select {
                out: selection,
                selector: vizier_rules::SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![candidates, controller],
                maximum: 2,
            },
            Operation::ApplyAction {
                kind: ActionKind::BatchSacrifice,
                inputs: vec![selection],
                continuation_slot: None,
                item_bound: 2,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn linked_destroy_source_and_target_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let source = Register::new(1, ValueType::Object);
    let target_object = Register::new(2, ValueType::Object);
    let objects = Register::new(3, ValueType::ObjectSet);
    let regeneration_allowed = Register::new(4, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, source],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::DestroyObjects),
        ]),
        operations: vec![
            Operation::Query {
                out: target_object,
                kind: QueryKind::TargetObject,
                inputs: vec![target],
            },
            Operation::Select {
                out: objects,
                selector: vizier_rules::SelectorKind::ObjectsFromPair,
                inputs: vec![target_object, source],
                maximum: 2,
            },
            Operation::ConstBool {
                out: regeneration_allowed,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                inputs: vec![objects, regeneration_allowed],
                continuation_slot: None,
                item_bound: 2,
            },
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::Return,
        ],
    }
}
