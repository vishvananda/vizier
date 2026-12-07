//! Continuous card-type contributions share the ordinary recipient capture.
use super::recipient_capture;
use crate::{EffectRecipient, PermanentType};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, ContributionKind, IR_VERSION, Operation, Program, ProgramKind, Register,
    ValueType,
};

pub(super) fn captured_card_type_contribution(
    recipient: EffectRecipient,
    card_types: &[PermanentType],
    subtype: Option<&str>,
    type_change: crate::CardTypeChangeMode,
) -> Option<Program> {
    let card_type_mask = card_types
        .iter()
        .fold(0u8, |mask, card_type| mask | card_type.runtime_bit());
    (card_type_mask != 0).then_some(())?;
    let subtype_tag = match subtype {
        Some(subtype) => crate::rules_text::characteristic_subtype_tag(subtype)?,
        None => -1,
    };
    let card_types_register = Register::new(0, ValueType::Int);
    let type_change_register = Register::new(1, ValueType::Int);
    let subtype_register = Register::new(2, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![recipient_capture(recipient)?],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: card_types_register,
                value: i64::from(card_type_mask),
            },
            Operation::ConstInt {
                out: type_change_register,
                value: type_change.runtime_tag(),
            },
            Operation::ConstInt {
                out: subtype_register,
                value: subtype_tag,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ChangeCardTypes,
                inputs: vec![card_types_register, type_change_register, subtype_register],
            },
            Operation::Return,
        ],
    })
}
