//! Bind a public object choice for a subsequent operation.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, Operation, Program,
    ProgramKind, RegionKind, Register, SELECTED_OBJECTS_CAPTURE, SelectorKind, ValueType,
};

use crate::{ColorSet, PermanentType, bound_library_move};
pub use bound_library_move::Destination;

/// The player dealt damage when no planeswalker is selected (CR 608.2d).
/// Both alternatives are public, with only one answer per resolution.
pub const RECIPIENT_PLAYER: CaptureSpec = CaptureSpec {
    tag: 65_455,
    kind: CaptureKind::ChosenValue,
    value_type: ValueType::Player,
};

#[path = "public_object_selection_actor.rs"]
mod actor;
pub use actor::{ChoiceActor, observed_actor};

#[path = "public_object_selection_prefix.rs"]
mod prefix;
pub use prefix::{PrefixedSelection, TargetedPrefix, decode_prefixed, prefixed_program};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    ControlledByChooser,
    CardType(PermanentType),
    NonCardType(PermanentType),
    Color(ColorSet),
    OtherThanSource,
    Nontoken,
    Tapped(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub count: u16,
    pub required: bool,
    pub filters: Vec<Filter>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectedEffect {
    Move(Destination),
    SetTapped(bool),
}

const SOURCE: Register = Register::new(0, ValueType::Object);
const CHOOSER: Register = Register::new(1, ValueType::Player);
const BATTLEFIELD: Register = Register::new(2, ValueType::Region);
const CANDIDATES: Register = Register::new(3, ValueType::ObjectSet);
const COUNT: Register = Register::new(4, ValueType::Int);
const CHOSEN: Register = Register::new(5, ValueType::ObjectSet);
const CAN_CHANGE_TAP_STATE: Register = Register::new(14, ValueType::ObjectSet);
const REQUIRED: Register = Register::new(15, ValueType::Bool);

#[must_use]
pub fn program(selection: &Selection, effect: SelectedEffect, kind: ProgramKind) -> Program {
    let mut required_capabilities = BTreeSet::from([
        Capability::RegionQuery,
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::ObjectSelection),
    ]);
    let mut operations = Vec::new();
    choose(selection, effect, &mut operations);
    match effect {
        SelectedEffect::Move(destination) => {
            required_capabilities.insert(Capability::ZoneMoveProposal);
            if destination.owned_region().is_some() {
                required_capabilities.insert(Capability::OwnerQuery);
            }
            let mut next_register = 6;
            let next = |kind| {
                let register = Register::new(next_register, kind);
                next_register += 1;
                register
            };
            operations.push(bound_library_move::encode(
                destination,
                CHOOSER,
                CHOSEN,
                selection.count,
                next,
            ));
        }
        SelectedEffect::SetTapped(tapped) => {
            required_capabilities.insert(Capability::CoreAction(ActionKind::SetObjectTapped));
            let value = Register::new(6, ValueType::Bool);
            operations.extend([
                Operation::ConstBool {
                    out: value,
                    value: tapped,
                },
                Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    inputs: vec![CHOSEN, value],
                    continuation_slot: None,
                    item_bound: selection.count,
                },
            ]);
        }
    }
    operations.push(Operation::Return);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![SOURCE, CHOOSER],
        captures: vec![CaptureSpec {
            tag: SELECTED_OBJECTS_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::ObjectSet,
        }],
        required_capabilities,
        operations,
    }
}

fn choose(selection: &Selection, effect: SelectedEffect, operations: &mut Vec<Operation>) {
    operations.extend([
        Operation::ResolveRegion {
            out: BATTLEFIELD,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        select(CANDIDATES, SelectorKind::ObjectsInRegion, vec![BATTLEFIELD]),
    ]);
    let mut candidates = CANDIDATES;
    for (index, filter) in (16..).step_by(2).zip(&selection.filters) {
        let literal = Register::new(index, ValueType::Int);
        let out = Register::new(index + 1, ValueType::ObjectSet);
        let (selector, operand) = match *filter {
            Filter::ControlledByChooser => {
                (SelectorKind::ObjectsInSetControlledByPlayer, Some(CHOOSER))
            }
            Filter::OtherThanSource => (SelectorKind::ObjectsInSetOtherThanObject, Some(SOURCE)),
            Filter::Nontoken => (SelectorKind::ObjectsInSetWithoutTokens, None),
            Filter::Tapped(true) => (SelectorKind::ObjectsInSetTapped, None),
            Filter::Tapped(false) => (SelectorKind::ObjectsInSetUntapped, None),
            Filter::CardType(kind) | Filter::NonCardType(kind) => {
                let selector = if matches!(filter, Filter::CardType(_)) {
                    SelectorKind::ObjectsInSetByCardType
                } else {
                    SelectorKind::ObjectsInSetWithoutCardType
                };
                operations.push(Operation::ConstInt {
                    out: literal,
                    value: i64::from(kind.runtime_bit()),
                });
                (selector, Some(literal))
            }
            Filter::Color(colors) => {
                operations.push(Operation::ConstInt {
                    out: literal,
                    value: i64::from(colors.bits()),
                });
                (SelectorKind::ObjectsInSetWithColor, Some(literal))
            }
        };
        let inputs = std::iter::once(candidates).chain(operand).collect();
        operations.push(select(out, selector, inputs));
        candidates = out;
    }
    if let SelectedEffect::SetTapped(tapped) = effect {
        // A resolving choice can name only objects that can change state.
        // A stun counter replaces the untap after the choice is made.
        let selector = if tapped {
            SelectorKind::ObjectsInSetUntapped
        } else {
            SelectorKind::ObjectsInSetTapped
        };
        operations.push(select(CAN_CHANGE_TAP_STATE, selector, vec![candidates]));
        candidates = CAN_CHANGE_TAP_STATE;
    }
    operations.push(Operation::ConstInt {
        out: COUNT,
        value: i64::from(selection.count),
    });
    let mut inputs = vec![CHOOSER, candidates, COUNT];
    if !selection.required {
        operations.push(Operation::ConstBool {
            out: REQUIRED,
            value: false,
        });
        inputs.push(REQUIRED);
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::ObjectSelection,
            inputs,
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::LoadCapture {
            out: CHOSEN,
            capture_tag: SELECTED_OBJECTS_CAPTURE,
        },
    ]);
}

fn select(out: Register, selector: SelectorKind, inputs: Vec<Register>) -> Operation {
    Operation::Select {
        out,
        selector,
        inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    }
}

#[must_use]
pub fn decode(candidate: &Program) -> Option<(Selection, SelectedEffect)> {
    let (selection, effect) = decode_effects(&candidate.operations)?;
    (program(&selection, effect, candidate.kind) == *candidate).then_some((selection, effect))
}

fn decode_effects(operations: &[Operation]) -> Option<(Selection, SelectedEffect)> {
    let [_, _, instructions @ .., Operation::Return] = operations else {
        return None;
    };
    let choice = instructions.iter().position(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                ..
            },
        )
    })?;
    let (prefix, choice_and_body) = instructions.split_at(choice);
    let (require_count, prefix) = match prefix {
        [
            prefix @ ..,
            Operation::ConstBool {
                out: REQUIRED,
                value: false,
            },
        ] => (false, prefix),
        _ => (true, prefix),
    };
    let [
        filters @ ..,
        Operation::ConstInt {
            out: COUNT,
            value: count,
        },
    ] = prefix
    else {
        return None;
    };
    let count = u16::try_from(*count).ok()?;
    if count == 0 || count > MAXIMUM_BOUNDED_ITEMS {
        return None;
    }
    let [_, _, body @ ..] = choice_and_body else {
        return None;
    };
    let effect = match body {
        [movement] => SelectedEffect::Move(bound_library_move::decode(
            movement, CHOOSER, CHOSEN, count,
        )?),
        [
            Operation::ConstBool { value, .. },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                ..
            },
        ] => SelectedEffect::SetTapped(*value),
        _ => return None,
    };
    let mut filters = match effect {
        SelectedEffect::Move(_) => filters,
        SelectedEffect::SetTapped(_) => filters.split_last()?.1,
    };
    let mut parsed = Vec::new();
    while !filters.is_empty() {
        let (filter, rest) = decode_filter(filters)?;
        parsed.push(filter);
        filters = rest;
    }
    let selection = Selection {
        count,
        required: require_count,
        filters: parsed,
    };
    Some((selection, effect))
}

fn decode_filter(operations: &[Operation]) -> Option<(Filter, &[Operation])> {
    use SelectorKind as Selector;
    let (literal, select) = match operations {
        [Operation::ConstInt { value, .. }, select @ ..] => (Some(*value), select),
        _ => (None, operations),
    };
    let [Operation::Select { selector, .. }, rest @ ..] = select else {
        return None;
    };
    let filter = match (selector, literal) {
        (Selector::ObjectsInSetControlledByPlayer, None) => Filter::ControlledByChooser,
        (Selector::ObjectsInSetOtherThanObject, None) => Filter::OtherThanSource,
        (Selector::ObjectsInSetWithoutTokens, None) => Filter::Nontoken,
        (Selector::ObjectsInSetTapped, None) => Filter::Tapped(true),
        (Selector::ObjectsInSetUntapped, None) => Filter::Tapped(false),
        (Selector::ObjectsInSetByCardType | Selector::ObjectsInSetWithoutCardType, Some(bit)) => {
            let kind = PermanentType::ALL
                .into_iter()
                .find(|kind| i64::from(kind.runtime_bit()) == bit)?;
            if *selector == Selector::ObjectsInSetByCardType {
                Filter::CardType(kind)
            } else {
                Filter::NonCardType(kind)
            }
        }
        (Selector::ObjectsInSetWithColor, Some(bits)) => {
            Filter::Color(ColorSet::from_bits(u8::try_from(bits).ok()?).ok()?)
        }
        _ => return None,
    };
    Some((filter, rest))
}
