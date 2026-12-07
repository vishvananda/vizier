//! Canonical typed program for an entry return with an optional subtype rider.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, IntegerComparison, IterationAuthority,
    Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind, Register, SelectorKind,
    ValueType,
};

#[must_use]
pub fn program(followup: Option<(&str, u16)>) -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let chosen = Register::new(2, ValueType::ObjectSet);
    let object = Register::new(3, ValueType::Object);
    let owner = Register::new(4, ValueType::Player);
    let hand = Register::new(5, ValueType::Region);
    let target = Register::new(6, ValueType::Target);
    let mut capabilities = BTreeSet::from([
        Capability::OwnerQuery,
        Capability::RegionQuery,
        Capability::ZoneMoveProposal,
    ]);
    let mut body = Vec::new();
    if let Some((subtype, count)) = followup {
        capabilities.extend([
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::InspectLibraryTop),
            Capability::CoreAction(ActionKind::ReorderRegionTop),
        ]);
        body.extend(rider_setup(source, chosen, subtype));
        // The count belongs to the surveil operation, not the return choice.
        body.extend(movement(object, owner, hand, target, controller));
        body.extend(rider_after(object, hand, controller, count));
    } else {
        body.extend(movement(object, owner, hand, target, controller));
    }
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, controller, chosen],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: capabilities,
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::ForEach {
                collection: chosen,
                item: object,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: body,
            },
            Operation::Return,
        ],
    }
}

fn movement(
    object: Register,
    owner: Register,
    hand: Register,
    target: Register,
    controller: Register,
) -> Vec<Operation> {
    vec![
        Operation::Query {
            out: owner,
            kind: QueryKind::ObjectOwner,
            inputs: vec![object],
        },
        Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(owner),
        },
        Operation::AsTarget {
            out: target,
            input: object,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![target, hand, controller],
        },
    ]
}

fn rider_setup(source: Register, chosen: Register, subtype: &str) -> Vec<Operation> {
    let other = Register::new(7, ValueType::ObjectSet);
    let subtype_register = Register::new(8, ValueType::Subtype);
    let matching = Register::new(9, ValueType::ObjectSet);
    let size = Register::new(10, ValueType::Int);
    let zero = Register::new(11, ValueType::Int);
    let qualifies = Register::new(12, ValueType::Bool);
    vec![
        Operation::Select {
            out: other,
            selector: SelectorKind::ObjectsInSetOtherThanObject,
            inputs: vec![chosen, source],
            maximum: 1,
        },
        Operation::ConstSubtype {
            out: subtype_register,
            value: subtype.to_owned(),
        },
        Operation::Select {
            out: matching,
            selector: SelectorKind::ObjectsInSetWithSubtype,
            inputs: vec![other, subtype_register],
            maximum: 1,
        },
        Operation::Query {
            out: size,
            kind: QueryKind::ObjectSetSize,
            inputs: vec![matching],
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: qualifies,
            left: size,
            right: zero,
            comparison: IntegerComparison::GreaterThan,
        },
    ]
}

fn rider_after(
    object: Register,
    hand: Register,
    controller: Register,
    count: u16,
) -> Vec<Operation> {
    let current = Register::new(13, ValueType::Object);
    let returned = Register::new(14, ValueType::Bool);
    let library = Register::new(15, ValueType::Region);
    let graveyard = Register::new(16, ValueType::Region);
    let amount = Register::new(17, ValueType::Int);
    vec![
        Operation::Query {
            out: current,
            kind: QueryKind::CurrentObject,
            inputs: vec![object],
        },
        Operation::Query {
            out: returned,
            kind: QueryKind::ObjectInRegion,
            inputs: vec![current, hand],
        },
        Operation::If {
            condition: Register::new(12, ValueType::Bool),
            then_operations: vec![Operation::If {
                condition: returned,
                then_operations: vec![
                    Operation::ResolveRegion {
                        out: library,
                        kind: RegionKind::Library,
                        owner: Some(controller),
                    },
                    Operation::ResolveRegion {
                        out: graveyard,
                        kind: RegionKind::Graveyard,
                        owner: Some(controller),
                    },
                    Operation::ConstInt {
                        out: amount,
                        value: i64::from(count),
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::InspectLibraryTop,
                        inputs: vec![controller, controller, amount],
                        continuation_slot: None,
                        item_bound: count,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::ReorderRegionTop,
                        inputs: vec![controller, library, amount, graveyard],
                        continuation_slot: Some(0),
                        item_bound: count,
                    },
                ],
                else_operations: Vec::new(),
            }],
            else_operations: Vec::new(),
        },
    ]
}

// Decode only a complete program, including pre-move capture and post-move
// success checks. Consumers never infer a contract from a capability alone.
#[must_use]
pub fn decode(program_value: &Program) -> Option<Option<(&str, u16)>> {
    let mut subtype = None;
    let mut count = None;
    find_rider(&program_value.operations, &mut subtype, &mut count);
    let followup = match (subtype, count) {
        (None, None) => None,
        (Some(subtype), Some(count))
            if count > 0 && count <= vizier_rules::MAXIMUM_BOUNDED_ITEMS =>
        {
            Some((subtype, count))
        }
        _ => return None,
    };
    (*program_value == program(followup)).then_some(followup)
}

fn find_rider<'a>(
    operations: &'a [Operation],
    subtype: &mut Option<&'a str>,
    count: &mut Option<u16>,
) {
    for op in operations {
        match op {
            Operation::ConstSubtype { value, .. } => *subtype = Some(value),
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                item_bound,
                ..
            } => *count = Some(*item_bound),
            Operation::ForEach { operations, .. } => find_rider(operations, subtype, count),
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                find_rider(then_operations, subtype, count);
                find_rider(else_operations, subtype, count);
            }
            _ => {}
        }
    }
}
