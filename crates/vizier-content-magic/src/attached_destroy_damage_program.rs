//! Ordered destruction of an enchanted object, controller damage and optional reattachment step.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind, Register,
    SELECTED_OBJECTS_CAPTURE, SelectorKind, ValueType,
};

#[must_use]
pub fn build(amount: i64, reattach: bool) -> Program {
    build_ordered(Some(amount), reattach)
}

#[must_use]
pub fn destroy_then_optional_reattach() -> Program {
    build_ordered(None, true)
}

#[must_use]
pub fn is_optional_reattachment(program: &Program) -> bool {
    !program
        .required_capabilities
        .contains(&Capability::DamageProposal)
        && matches!(
            program.operations.get(4),
            Some(Operation::Query {
                kind: QueryKind::Controller,
                ..
            })
        )
        && *program == destroy_then_optional_reattach()
}

#[must_use]
pub fn is_reattachment(program: &Program) -> bool {
    decode(program, true).is_some() || is_optional_reattachment(program)
}

fn build_ordered(amount: Option<i64>, reattach: bool) -> Program {
    let source = Register::new(0, ValueType::Object);
    let attached = Register::new(1, ValueType::Object);
    let player = Register::new(2, ValueType::Player);
    let target = Register::new(3, ValueType::ObjectSet);
    let regeneration = Register::new(4, ValueType::Bool);
    let controller = Operation::Query {
        out: player,
        kind: QueryKind::Controller,
        inputs: vec![attached],
    };
    let mut program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: if reattach {
            vec![source, attached]
        } else {
            vec![source]
        },
        captures: if reattach {
            vec![CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            }]
        } else {
            Vec::new()
        },
        required_capabilities: BTreeSet::from([
            Capability::ControllerQuery,
            Capability::CoreAction(ActionKind::DestroyObjects),
        ]),
        operations: vec![
            if reattach {
                Operation::Capture {
                    capture_tag: 0,
                    value: source,
                }
            } else {
                Operation::Query {
                    out: attached,
                    kind: QueryKind::AttachedObject,
                    inputs: vec![source],
                }
            },
            Operation::AsObjectSet {
                out: target,
                input: attached,
            },
            Operation::ConstBool {
                out: regeneration,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                inputs: vec![target, regeneration],
                continuation_slot: None,
                item_bound: 1,
            },
        ],
    };
    if let Some(amount) = amount {
        let damage = Register::new(5, ValueType::Int);
        program
            .required_capabilities
            .insert(Capability::DamageProposal);
        program.operations.insert(1, controller);
        program.operations.extend([
            Operation::ConstInt {
                out: damage,
                value: amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![player, damage],
            },
        ]);
    } else {
        // Query only after destruction and its replacements have applied.
        program.operations.push(controller);
    }
    if !reattach {
        program.required_capabilities.insert(Capability::StateQuery);
    }
    program.required_capabilities.extend(
        ActionKind::DestroyObjects
            .contract()
            .required_capabilities
            .iter()
            .copied(),
    );
    if reattach {
        append_attachment(&mut program, source, player);
    }
    program.operations.push(Operation::Return);
    program
}

fn append_attachment(program: &mut Program, source: Register, player: Register) {
    let region = Register::new(6, ValueType::Region);
    let objects = Register::new(7, ValueType::ObjectSet);
    let mask = Register::new(8, ValueType::Int);
    let lands = Register::new(9, ValueType::ObjectSet);
    let legal = Register::new(14, ValueType::ObjectSet);
    let count = Register::new(10, ValueType::Int);
    let chosen = Register::new(11, ValueType::ObjectSet);
    let item = Register::new(12, ValueType::Object);
    let target = Register::new(13, ValueType::Target);
    program.captures.push(CaptureSpec {
        tag: SELECTED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    program.required_capabilities.extend([
        Capability::RegionQuery,
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::ObjectSelection),
        Capability::CoreAction(ActionKind::AttachSourceToTarget),
    ]);
    program.required_capabilities.extend(
        ActionKind::AttachSourceToTarget
            .contract()
            .required_capabilities
            .iter()
            .copied(),
    );
    program.operations.extend([
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsInRegion,
            inputs: vec![region],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt {
            out: mask,
            value: i64::from(crate::PermanentType::Land.runtime_bit()),
        },
        Operation::Select {
            out: lands,
            selector: SelectorKind::ObjectsInSetByCardType,
            inputs: vec![objects, mask],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: legal,
            selector: SelectorKind::ObjectsInSetEnchantableByObject,
            inputs: vec![lands, source],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt {
            out: count,
            value: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::ObjectSelection,
            inputs: vec![player, legal, count],
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::LoadCapture {
            out: chosen,
            capture_tag: SELECTED_OBJECTS_CAPTURE,
        },
        Operation::ForEach {
            collection: chosen,
            item,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::AsTarget {
                    out: target,
                    input: item,
                },
                Operation::ApplyAction {
                    kind: ActionKind::AttachSourceToTarget,
                    inputs: vec![target],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ],
        },
    ]);
}

/// Require the complete typed program, including all operands and choice order.
#[must_use]
pub fn decode(program: &Program, reattach: bool) -> Option<i64> {
    let Operation::ConstInt { value: amount, .. } = program.operations.get(5)? else {
        return None;
    };
    (*amount > 0 && *program == build(*amount, reattach)).then_some(*amount)
}

/// Destruction of the captured event subject, with ordinary regeneration.
#[must_use]
pub fn destroy_subject() -> Program {
    let subject = Register::new(0, ValueType::Object);
    let objects = Register::new(1, ValueType::ObjectSet);
    let regeneration = Register::new(2, ValueType::Bool);
    let mut required_capabilities =
        BTreeSet::from([Capability::CoreAction(ActionKind::DestroyObjects)]);
    required_capabilities.extend(
        ActionKind::DestroyObjects
            .contract()
            .required_capabilities
            .iter()
            .copied(),
    );
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject],
        captures: Vec::new(),
        required_capabilities,
        operations: vec![
            Operation::AsObjectSet {
                out: objects,
                input: subject,
            },
            Operation::ConstBool {
                out: regeneration,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                inputs: vec![objects, regeneration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

/// Run the effect on the observed object only if it did not attack this turn.
#[must_use]
pub fn if_subject_did_not_attack(
    mut program: Program,
    subject: Register,
    attacked: Register,
) -> Program {
    let mut effect = std::mem::take(&mut program.operations);
    let end = effect.pop();
    debug_assert_eq!(end, Some(Operation::Return));
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations = vec![
        Operation::Query {
            out: attacked,
            kind: QueryKind::ObjectAttackedThisTurn,
            inputs: vec![subject],
        },
        Operation::If {
            condition: attacked,
            then_operations: Vec::new(),
            else_operations: effect,
        },
        Operation::Return,
    ];
    program
}

#[must_use]
pub fn destroy_subject_if_it_did_not_attack() -> Program {
    let program = destroy_subject();
    let subject = program.parameters[0];
    if_subject_did_not_attack(program, subject, Register::new(3, ValueType::Bool))
}
