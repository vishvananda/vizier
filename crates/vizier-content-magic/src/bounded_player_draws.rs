//! Canonical resolution program for coordinated bounded draws.
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, ValueType,
};

const CONTROLLER: Register = Register::new(0, ValueType::Player);
const MAXIMUM: Register = Register::new(1, ValueType::Int);
const OTHERS: Register = Register::new(2, ValueType::Bool);
const SHORTFALL: Register = Register::new(3, ValueType::Int);
const ACTION: ActionKind = ActionKind::BoundedPlayerDraws;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Terms {
    pub maximum: u16,
    pub other_players_only: bool,
    pub life_per_undrawn_card: u16,
}

impl Terms {
    #[must_use]
    pub const fn valid(self) -> bool {
        self.maximum > 0
            && self.maximum <= MAXIMUM_BOUNDED_ITEMS
            && (self.maximum as u32) * (self.life_per_undrawn_card as u32)
                <= MAXIMUM_BOUNDED_ITEMS as u32
    }
}

#[must_use]
pub fn program(kind: ProgramKind, terms: Terms) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![CONTROLLER],
        captures: Vec::new(),
        required_capabilities: ACTION
            .contract()
            .required_capabilities
            .iter()
            .copied()
            .chain([Capability::CoreAction(ACTION)])
            .collect(),
        operations: vec![
            Operation::ConstInt {
                out: MAXIMUM,
                value: i64::from(terms.maximum),
            },
            Operation::ConstBool {
                out: OTHERS,
                value: terms.other_players_only,
            },
            Operation::ConstInt {
                out: SHORTFALL,
                value: i64::from(terms.life_per_undrawn_card),
            },
            Operation::ApplyAction {
                kind: ACTION,
                inputs: vec![CONTROLLER, MAXIMUM, OTHERS, SHORTFALL],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn decode(value: &Program) -> Option<Terms> {
    let [
        Operation::ConstInt {
            out: MAXIMUM,
            value: maximum,
        },
        Operation::ConstBool {
            out: OTHERS,
            value: others,
        },
        Operation::ConstInt {
            out: SHORTFALL,
            value: life,
        },
        Operation::ApplyAction {
            kind: ACTION,
            inputs,
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = value.operations.as_slice()
    else {
        return None;
    };
    let terms = Terms {
        maximum: u16::try_from(*maximum).ok()?,
        other_players_only: *others,
        life_per_undrawn_card: u16::try_from(*life).ok()?,
    };
    (terms.valid()
        && matches!(
            value.kind,
            ProgramKind::Resolution | ProgramKind::TriggerResolution
        )
        && value.version == IR_VERSION
        && value.continuation_version == CONTINUATION_VERSION
        && value.parameters == [CONTROLLER]
        && value.captures.is_empty()
        && inputs == &[CONTROLLER, MAXIMUM, OTHERS, SHORTFALL]
        && value.required_capabilities.len() == ACTION.contract().required_capabilities.len() + 1
        && value
            .required_capabilities
            .contains(&Capability::CoreAction(ACTION))
        && ACTION
            .contract()
            .required_capabilities
            .iter()
            .all(|item| value.required_capabilities.contains(item)))
    .then_some(terms)
}
