//! A fixed target modifier followed by a nontargeting Equipment choice.
use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION,
    IntegerComparison, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind,
    QueryKind, RegionKind, Register, SELECTED_OBJECTS_CAPTURE, SelectorKind, ValueType,
};

const TARGET: Register = Register::new(0, ValueType::Target);
const ABILITY: Register = Register::new(1, ValueType::Ability);
const CONTROLLER: Register = Register::new(2, ValueType::Player);
const POWER: Register = Register::new(3, ValueType::Int);
const TOUGHNESS: Register = Register::new(4, ValueType::Int);
const DURATION: Register = Register::new(5, ValueType::Duration);
const UNTAPPED: Register = Register::new(6, ValueType::Bool);
const HOST: Register = Register::new(7, ValueType::Object);
const HOST_SET: Register = Register::new(8, ValueType::ObjectSet);
const HOST_SUBTYPE: Register = Register::new(9, ValueType::Subtype);
const MATCHING_HOST: Register = Register::new(10, ValueType::ObjectSet);
const HOST_COUNT: Register = Register::new(11, ValueType::Int);
const ONE: Register = Register::new(12, ValueType::Int);
const MATCHES: Register = Register::new(13, ValueType::Bool);
const BATTLEFIELD: Register = Register::new(14, ValueType::Region);
const PERMANENTS: Register = Register::new(15, ValueType::ObjectSet);
const EQUIPMENT_SUBTYPE: Register = Register::new(16, ValueType::Subtype);
const CONTROLLED: Register = Register::new(17, ValueType::ObjectSet);
const EQUIPMENT: Register = Register::new(18, ValueType::ObjectSet);
const SELECTED: Register = Register::new(19, ValueType::ObjectSet);
const ITEM: Register = Register::new(20, ValueType::Object);
const ATTACHMENT: Register = Register::new(21, ValueType::Target);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetEquipmentAttachment<'a> {
    pub power: i64,
    pub toughness: i64,
    pub subtype: &'a str,
    pub untap: bool,
}

impl TargetEquipmentAttachment<'_> {
    #[must_use]
    pub fn program(self) -> Program {
        let mut operations = vec![Operation::ValidateTarget {
            target: TARGET,
            target_spec: 1,
        }];
        let mut required_capabilities = BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::PlayerDecision,
        ]);
        for kind in [
            ActionKind::CreateContinuousEffect,
            ActionKind::ObjectSelection,
            ActionKind::AttachTargetToTarget,
        ]
        .into_iter()
        .chain(self.untap.then_some(ActionKind::SetObjectTapped))
        {
            required_capabilities.insert(Capability::CoreAction(kind));
            required_capabilities.extend(kind.contract().required_capabilities);
        }
        if self.untap {
            operations.extend([
                Operation::ConstBool {
                    out: UNTAPPED,
                    value: false,
                },
                action(ActionKind::SetObjectTapped, vec![TARGET, UNTAPPED]),
            ]);
        }
        operations.extend([
            Operation::ConstInt {
                out: POWER,
                value: self.power,
            },
            Operation::ConstInt {
                out: TOUGHNESS,
                value: self.toughness,
            },
            Operation::Capture {
                capture_tag: 0,
                value: TARGET,
            },
            Operation::Capture {
                capture_tag: 1,
                value: POWER,
            },
            Operation::Capture {
                capture_tag: 2,
                value: TOUGHNESS,
            },
            Operation::ConstDuration {
                out: DURATION,
                value: vizier_rules::DurationKind::UntilEndOfTurn,
            },
            action(ActionKind::CreateContinuousEffect, vec![ABILITY, DURATION]),
            Operation::Query {
                out: HOST,
                kind: QueryKind::TargetObject,
                inputs: vec![TARGET],
            },
            Operation::AsObjectSet {
                out: HOST_SET,
                input: HOST,
            },
            Operation::ConstSubtype {
                out: HOST_SUBTYPE,
                value: self.subtype.to_owned(),
            },
            Operation::Select {
                out: MATCHING_HOST,
                selector: SelectorKind::ObjectsInSetWithSubtype,
                inputs: vec![HOST_SET, HOST_SUBTYPE],
                maximum: 1,
            },
            Operation::Query {
                out: HOST_COUNT,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![MATCHING_HOST],
            },
            Operation::ConstInt { out: ONE, value: 1 },
            Operation::CompareInt {
                out: MATCHES,
                left: HOST_COUNT,
                right: ONE,
                comparison: IntegerComparison::Equal,
            },
            Operation::If {
                condition: MATCHES,
                then_operations: selection(),
                else_operations: Vec::new(),
            },
            Operation::Return,
        ]);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![TARGET, ABILITY, CONTROLLER],
            captures: vec![
                CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::LockedTarget,
                    value_type: ValueType::Target,
                },
                CaptureSpec {
                    tag: 1,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Int,
                },
                CaptureSpec {
                    tag: 2,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Int,
                },
                CaptureSpec {
                    tag: SELECTED_OBJECTS_CAPTURE,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::ObjectSet,
                },
            ],
            required_capabilities,
            operations,
        }
    }
}

fn action(kind: ActionKind, inputs: Vec<Register>) -> Operation {
    Operation::ApplyAction {
        kind,
        inputs,
        continuation_slot: None,
        item_bound: 1,
    }
}

fn selection() -> Vec<Operation> {
    vec![
        Operation::ResolveRegion {
            out: BATTLEFIELD,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Select {
            out: PERMANENTS,
            selector: SelectorKind::ObjectsInRegion,
            inputs: vec![BATTLEFIELD],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: CONTROLLED,
            selector: SelectorKind::ObjectsInSetControlledByPlayer,
            inputs: vec![PERMANENTS, CONTROLLER],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstSubtype {
            out: EQUIPMENT_SUBTYPE,
            value: "Equipment".to_owned(),
        },
        Operation::Select {
            out: EQUIPMENT,
            selector: SelectorKind::ObjectsInSetWithSubtype,
            inputs: vec![CONTROLLED, EQUIPMENT_SUBTYPE],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ApplyAction {
            kind: ActionKind::ObjectSelection,
            inputs: vec![CONTROLLER, EQUIPMENT, ONE],
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::LoadCapture {
            out: SELECTED,
            capture_tag: SELECTED_OBJECTS_CAPTURE,
        },
        Operation::ForEach {
            collection: SELECTED,
            item: ITEM,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::AsTarget {
                    out: ATTACHMENT,
                    input: ITEM,
                },
                action(ActionKind::AttachTargetToTarget, vec![ATTACHMENT, TARGET]),
            ],
        },
    ]
}

/// Decode only the canonical sequence, including the locked target and cardinality.
#[must_use]
pub fn decode(program: &Program) -> Option<TargetEquipmentAttachment<'_>> {
    let untap = matches!(program.operations.get(1)?, Operation::ConstBool { .. });
    let start = if untap { 3 } else { 1 };
    let [
        Operation::ConstInt { value: power, .. },
        Operation::ConstInt {
            value: toughness, ..
        },
        ..,
        Operation::ConstSubtype { value: subtype, .. },
        _,
        _,
        _,
        _,
        Operation::If { .. },
        Operation::Return,
    ] = program.operations.get(start..)?
    else {
        return None;
    };
    let shape = TargetEquipmentAttachment {
        power: *power,
        toughness: *toughness,
        subtype,
        untap,
    };
    (*program == shape.program()).then_some(shape)
}
