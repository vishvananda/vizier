use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, ContributionKind, IR_VERSION,
    Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

pub(super) fn program(source_attachment_exempt: bool) -> Program {
    let source = Register::new(0, ValueType::Object);
    let color = Register::new(1, ValueType::Int);
    let exemption = Register::new(2, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::LoadCapture {
                out: source,
                capture_tag: 0,
            },
            Operation::Query {
                out: color,
                kind: QueryKind::ObjectChosenColor,
                inputs: vec![source],
            },
            Operation::ConstBool {
                out: exemption,
                value: source_attachment_exempt,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ProtectionFromColor,
                inputs: vec![color, exemption],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn lower_effect(effect: &crate::EffectSpec) -> Option<Program> {
    let (color, exempt) = match effect {
        crate::EffectSpec::StaticProtectionFromColor(color) => (*color, false),
        crate::EffectSpec::StaticAttachedProtectionFromColor {
            color,
            source_attachment_exempt,
            ..
        } => (*color, *source_attachment_exempt),
        _ => return None,
    };
    color_program(color, exempt)
}

pub(crate) fn color_program(
    color: vizier_content_magic::PermanentSetColor,
    exempt: bool,
) -> Option<Program> {
    match color {
        vizier_content_magic::PermanentSetColor::Constant(color) => {
            Some(super::static_protection_from_color_program(color, exempt))
        }
        vizier_content_magic::PermanentSetColor::SourceChosenColor { slot: 0 } => {
            Some(program(exempt))
        }
        vizier_content_magic::PermanentSetColor::SourceChosenColor { slot: _ }
        | vizier_content_magic::PermanentSetColor::AnyOfTwo(_, _) => None,
    }
}

#[cfg(test)]
#[path = "compiler_static_chosen_color_protection_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    tests::compiles_and_renders_floating_shield_chosen_color_protection();
}
