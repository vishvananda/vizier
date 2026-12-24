use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use crate::{AbilityKind, EffectRecipient, EffectSpec};

pub(super) fn lower_effect(kind: AbilityKind, effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::ChooseStoredInteger {
        timing: crate::StoredIntegerTiming::Resolution,
        recipient,
        slot,
        minimum,
        maximum,
        optional,
    }) = effect
    else {
        return None;
    };
    if *recipient != EffectRecipient::Source || minimum > maximum {
        return None;
    }
    let program_kind = match kind {
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Activated | AbilityKind::Spell => ProgramKind::Resolution,
        AbilityKind::Static => return None,
    };
    lower_resolution(*slot, *minimum, *maximum, *optional, program_kind)
}

pub(crate) fn lower_resolution(
    slot: u16,
    minimum: i64,
    maximum: i64,
    optional: bool,
    program_kind: ProgramKind,
) -> Option<Program> {
    if minimum > maximum
        || !matches!(
            program_kind,
            ProgramKind::Resolution | ProgramKind::TriggerResolution
        )
    {
        return None;
    }
    let source = Register::new(0, ValueType::Target);
    let chosen = Register::new(1, ValueType::Int);
    let slot_register = Register::new(2, ValueType::Int);
    let minimum_register = Register::new(3, ValueType::Int);
    let maximum_register = Register::new(4, ValueType::Int);
    let optional_register = Register::new(5, ValueType::Bool);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: program_kind,
        parameters: vec![source, chosen],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseObjectInteger),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: slot_register,
                value: i64::from(slot),
            },
            Operation::ConstInt {
                out: minimum_register,
                value: minimum,
            },
            Operation::ConstInt {
                out: maximum_register,
                value: maximum,
            },
            Operation::ConstBool {
                out: optional_register,
                value: optional,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseObjectInteger,
                inputs: vec![
                    source,
                    chosen,
                    slot_register,
                    minimum_register,
                    maximum_register,
                    optional_register,
                ],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn lower_entry_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::ChooseStoredInteger {
        timing: crate::StoredIntegerTiming::Entry,
        recipient: EffectRecipient::Source,
        slot,
        minimum,
        maximum,
        optional: false,
    }) = *effect
    else {
        return None;
    };
    lower_entry(slot, minimum, maximum)
}

pub(super) fn lower_entry(slot: u16, minimum: i64, maximum: i64) -> Option<Program> {
    (minimum <= maximum).then(|| {
        let slot_register = Register::new(0, ValueType::Int);
        let minimum_register = Register::new(1, ValueType::Int);
        let maximum_register = Register::new(2, ValueType::Int);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Replacement,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::ChooseEntryObjectInteger),
            ]),
            operations: vec![
                Operation::ConstInt {
                    out: slot_register,
                    value: i64::from(slot),
                },
                Operation::ConstInt {
                    out: minimum_register,
                    value: minimum,
                },
                Operation::ConstInt {
                    out: maximum_register,
                    value: maximum,
                },
                Operation::ApplyAction {
                    kind: ActionKind::ChooseEntryObjectInteger,
                    inputs: vec![slot_register, minimum_register, maximum_register],
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ],
        }
    })
}

/// "Pay any amount of life" as the permanent enters: the controller's life
/// total is the only bound (CR 119.4).
pub(super) fn lower_entry_life_total_payment(slot: u16) -> Program {
    let source = Register::new(0, ValueType::Object);
    let slot_register = Register::new(1, ValueType::Int);
    let minimum_register = Register::new(2, ValueType::Int);
    let controller_register = Register::new(3, ValueType::Player);
    let maximum_register = Register::new(4, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseEntryObjectInteger),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: slot_register,
                value: i64::from(slot),
            },
            Operation::ConstInt {
                out: minimum_register,
                value: 0,
            },
            Operation::Query {
                out: controller_register,
                kind: vizier_rules::QueryKind::Controller,
                inputs: vec![source],
            },
            Operation::Query {
                out: maximum_register,
                kind: vizier_rules::QueryKind::PlayerLifeTotal,
                inputs: vec![controller_register],
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryObjectInteger,
                inputs: vec![slot_register, minimum_register, maximum_register],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn lower_entry_life_payment(slot: u16, maximum: crate::CharacteristicCount) -> Program {
    let source = Register::new(0, ValueType::Object);
    let slot_register = Register::new(1, ValueType::Int);
    let minimum_register = Register::new(2, ValueType::Int);
    let selector_register = Register::new(3, ValueType::Int);
    let maximum_register = Register::new(4, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseEntryObjectInteger),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: slot_register,
                value: i64::from(slot),
            },
            Operation::ConstInt {
                out: minimum_register,
                value: 0,
            },
            Operation::ConstInt {
                out: selector_register,
                value: maximum.runtime_tag(),
            },
            Operation::Query {
                out: maximum_register,
                kind: vizier_rules::QueryKind::ObjectCharacteristicCount,
                inputs: vec![source, selector_register],
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryObjectInteger,
                inputs: vec![slot_register, minimum_register, maximum_register],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
