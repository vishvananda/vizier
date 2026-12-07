use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, ContributionKind, IR_VERSION, Operation, Program, ProgramKind, Register,
    ValueType,
};

use crate::compiler_continuous_captures::{
    source_attachment_keyword_effect_captures, target_value_effect_captures,
};

use super::{KEYWORD_CAPTURE, SOURCE_ATTACHMENT_KEYWORD_CAPTURE};

pub(super) fn captured_source_attachment_keyword_removal_contribution() -> Program {
    let keyword = Register::new(0, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: source_attachment_keyword_effect_captures(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: keyword,
                capture_tag: SOURCE_ATTACHMENT_KEYWORD_CAPTURE,
            },
            Operation::EmitContribution {
                kind: ContributionKind::RemoveKeyword,
                inputs: vec![keyword],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn captured_target_keyword_removal_contribution() -> Program {
    let keyword = Register::new(0, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: target_value_effect_captures(KEYWORD_CAPTURE),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: keyword,
                capture_tag: KEYWORD_CAPTURE,
            },
            Operation::EmitContribution {
                kind: ContributionKind::RemoveKeyword,
                inputs: vec![keyword],
            },
            Operation::Return,
        ],
    }
}
