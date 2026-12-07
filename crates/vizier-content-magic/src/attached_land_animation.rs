//! Canonical program for a temporary characteristic change to the attached object.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, IterationAuthority, Operation, Program, ProgramKind, Register, SelectorKind,
    ValueType,
};
const TARGET_CAPTURE: u16 = 0;
const POWER_CAPTURE: u16 = 1;
const TOUGHNESS_CAPTURE: u16 = 2;
const COLOR_CAPTURE: u16 = 3;
const KEYWORD_CAPTURE: u16 = 4;

#[must_use]
pub fn program(
    power_value: i64,
    toughness_value: i64,
    color_value: crate::ManaColor,
    keyword_effect: Option<crate::GrantedKeyword>,
) -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let attached = Register::new(2, ValueType::ObjectSet);
    let relation = Register::new(3, ValueType::Int);
    let object = Register::new(4, ValueType::Object);
    let target = Register::new(5, ValueType::Target);
    let power = Register::new(6, ValueType::Int);
    let toughness = Register::new(7, ValueType::Int);
    let color = Register::new(8, ValueType::Int);
    let duration = Register::new(9, ValueType::Duration);
    let keyword = Register::new(10, ValueType::Int);

    let mut captures = vec![
        CaptureSpec {
            tag: TARGET_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        },
        CaptureSpec {
            tag: POWER_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
        CaptureSpec {
            tag: TOUGHNESS_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
        CaptureSpec {
            tag: COLOR_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
    ];
    let mut body = vec![
        Operation::AsTarget {
            out: target,
            input: object,
        },
        Operation::Capture {
            capture_tag: TARGET_CAPTURE,
            value: target,
        },
    ];
    if keyword_effect.is_some() {
        captures.push(CaptureSpec {
            tag: KEYWORD_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        });
    }
    body.extend([
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration],
            continuation_slot: None,
            item_bound: 1,
        },
    ]);

    let mut setup = vec![
        Operation::ConstInt {
            out: relation,
            value: vizier_rules::ObjectRelationKind::Attachment.runtime_tag(),
        },
        Operation::ConstInt {
            out: power,
            value: power_value,
        },
        Operation::ConstInt {
            out: toughness,
            value: toughness_value,
        },
        Operation::ConstInt {
            out: color,
            value: color_value as i64,
        },
    ];
    setup.extend([
        Operation::Capture {
            capture_tag: POWER_CAPTURE,
            value: power,
        },
        Operation::Capture {
            capture_tag: TOUGHNESS_CAPTURE,
            value: toughness,
        },
        Operation::Capture {
            capture_tag: COLOR_CAPTURE,
            value: color,
        },
    ]);
    if let Some(keyword_value) = keyword_effect {
        setup.extend([
            Operation::ConstInt {
                out: keyword,
                value: keyword_value.runtime_tag(),
            },
            Operation::Capture {
                capture_tag: KEYWORD_CAPTURE,
                value: keyword,
            },
        ]);
    }
    setup.extend([
        Operation::Select {
            out: attached,
            selector: SelectorKind::RelatedObjectsOfObject,
            inputs: vec![source, relation],
            maximum: 1,
        },
        Operation::ForEach {
            collection: attached,
            item: object,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations: body,
        },
        Operation::Return,
    ]);

    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, ability],
        captures,
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: setup,
    }
}
