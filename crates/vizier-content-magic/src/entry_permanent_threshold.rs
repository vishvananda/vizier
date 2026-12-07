//! The typed permanent-count exception for an entry-tapped replacement.

use crate::PermanentType;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    QueryKind, Register, ValueType,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryPermanentCountBound {
    AtLeast(u16),
    AtMost(u16),
}

impl EntryPermanentCountBound {
    #[must_use]
    pub const fn count(self) -> u16 {
        match self {
            Self::AtLeast(count) | Self::AtMost(count) => count,
        }
    }

    #[must_use]
    pub const fn is_minimum(self) -> bool {
        matches!(self, Self::AtLeast(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryPermanentThreshold {
    pub card_type: PermanentType,
    pub basic_only: bool,
    pub exclude_source: bool,
    pub bound: EntryPermanentCountBound,
}

impl EntryPermanentThreshold {
    /// Recover the typed predicate from the verified query operands.
    #[must_use]
    pub fn from_operands(
        card_type: i64,
        basic_only: bool,
        exclude_source: bool,
        minimum: bool,
        count: i64,
    ) -> Option<Self> {
        let card_type = PermanentType::ALL
            .into_iter()
            .find(|kind| i64::from(kind.runtime_bit()) == card_type)?;
        let count = u16::try_from(count).ok()?;
        let bound = if minimum {
            EntryPermanentCountBound::AtLeast(count)
        } else {
            EntryPermanentCountBound::AtMost(count)
        };
        Some(Self {
            card_type,
            basic_only,
            exclude_source,
            bound,
        })
    }
}

const INCOMING: Register = Register::new(0, ValueType::Target);
const CONTROLLER: Register = Register::new(1, ValueType::Player);
const CARD_TYPE: Register = Register::new(2, ValueType::Int);
const BASIC_ONLY: Register = Register::new(3, ValueType::Bool);
const EXCLUDE_SOURCE: Register = Register::new(4, ValueType::Bool);
const MINIMUM: Register = Register::new(5, ValueType::Bool);
const COUNT: Register = Register::new(6, ValueType::Int);
const SATISFIED: Register = Register::new(7, ValueType::Bool);
const TAPPED: Register = Register::new(8, ValueType::Bool);

const QUERY_INPUTS: [Register; 7] = [
    INCOMING,
    CONTROLLER,
    CARD_TYPE,
    BASIC_ONLY,
    EXCLUDE_SOURCE,
    MINIMUM,
    COUNT,
];
const CAPABILITIES: [Capability; 2] = [
    Capability::StateQuery,
    Capability::CoreAction(ActionKind::SetObjectTapped),
];

/// The incoming controller and object identity come from the entry request.
#[must_use]
pub fn enters_tapped_unless_permanents_program(threshold: EntryPermanentThreshold) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![INCOMING, CONTROLLER],
        captures: Vec::new(),
        required_capabilities: CAPABILITIES.into(),
        operations: vec![
            Operation::ConstInt {
                out: CARD_TYPE,
                value: i64::from(threshold.card_type.runtime_bit()),
            },
            Operation::ConstBool {
                out: BASIC_ONLY,
                value: threshold.basic_only,
            },
            Operation::ConstBool {
                out: EXCLUDE_SOURCE,
                value: threshold.exclude_source,
            },
            Operation::ConstBool {
                out: MINIMUM,
                value: threshold.bound.is_minimum(),
            },
            Operation::ConstInt {
                out: COUNT,
                value: i64::from(threshold.bound.count()),
            },
            Operation::Query {
                out: SATISFIED,
                kind: QueryKind::ControlledPermanentThreshold,
                inputs: QUERY_INPUTS.into(),
            },
            Operation::ConstBool {
                out: TAPPED,
                value: true,
            },
            Operation::If {
                condition: SATISFIED,
                then_operations: Vec::new(),
                else_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    inputs: vec![INCOMING, TAPPED],
                    continuation_slot: None,
                    item_bound: 1,
                }],
            },
            Operation::Return,
        ],
    }
}

// Read the exact builder shape without allocating another program on entry.
pub(crate) fn decode(program: &Program) -> Option<EntryPermanentThreshold> {
    let [
        Operation::ConstInt {
            out: CARD_TYPE,
            value: card_type,
        },
        Operation::ConstBool {
            out: BASIC_ONLY,
            value: basic_only,
        },
        Operation::ConstBool {
            out: EXCLUDE_SOURCE,
            value: exclude_source,
        },
        Operation::ConstBool {
            out: MINIMUM,
            value: minimum,
        },
        Operation::ConstInt {
            out: COUNT,
            value: count,
        },
        Operation::Query {
            out: SATISFIED,
            kind: QueryKind::ControlledPermanentThreshold,
            inputs,
        },
        Operation::ConstBool {
            out: TAPPED,
            value: true,
        },
        Operation::If {
            condition: SATISFIED,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: tap_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = else_operations.as_slice()
    else {
        return None;
    };
    if program.kind != ProgramKind::Replacement
        || program.version != IR_VERSION
        || program.continuation_version != CONTINUATION_VERSION
        || program.parameters != [INCOMING, CONTROLLER]
        || !program.captures.is_empty()
        || program.required_capabilities.len() != CAPABILITIES.len()
        || !CAPABILITIES
            .iter()
            .all(|capability| program.required_capabilities.contains(capability))
        || inputs.as_slice() != QUERY_INPUTS
        || !then_operations.is_empty()
        || tap_inputs.as_slice() != [INCOMING, TAPPED]
    {
        return None;
    }
    EntryPermanentThreshold::from_operands(
        *card_type,
        *basic_only,
        *exclude_source,
        *minimum,
        *count,
    )
}
