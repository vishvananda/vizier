//! The capture layout shared by continuous-effect resolution programs and
//! their contribution programs.

use vizier_rules::{CaptureKind, CaptureSpec, ValueType};

use crate::EffectRecipient;

use super::compiler_continuous_effect::{
    COMBINED_KEYWORD_CAPTURE, CONTROLLER_CAPTURE, POWER_CAPTURE, SOURCE_ATTACHMENT_KEYWORD_CAPTURE,
    TARGET_CAPTURE, TOUGHNESS_CAPTURE,
};

pub(super) const SOURCE_CHOSEN_COLOR_CAPTURE: u16 = 1;

pub(super) fn effect_captures() -> Vec<CaptureSpec> {
    vec![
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
    ]
}

pub(super) fn combined_pump_keyword_captures() -> Vec<CaptureSpec> {
    let mut captures = effect_captures();
    captures.push(CaptureSpec {
        tag: COMBINED_KEYWORD_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    });
    captures
}

pub(super) fn target_value_effect_captures(value_capture: u16) -> Vec<CaptureSpec> {
    vec![
        CaptureSpec {
            tag: TARGET_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        },
        CaptureSpec {
            tag: value_capture,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
    ]
}

pub(super) fn source_controller_effect_captures() -> Vec<CaptureSpec> {
    vec![
        CaptureSpec {
            tag: TARGET_CAPTURE,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        },
        CaptureSpec {
            tag: CONTROLLER_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Target,
        },
    ]
}

pub(super) fn target_controller_effect_captures() -> Vec<CaptureSpec> {
    vec![
        CaptureSpec {
            tag: TARGET_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        },
        CaptureSpec {
            tag: CONTROLLER_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Target,
        },
    ]
}

pub(super) fn target_effect_captures() -> Vec<CaptureSpec> {
    vec![CaptureSpec {
        tag: TARGET_CAPTURE,
        kind: CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    }]
}

pub(super) fn source_chosen_color_effect_captures() -> Vec<CaptureSpec> {
    vec![
        CaptureSpec {
            tag: TARGET_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        },
        CaptureSpec {
            tag: SOURCE_CHOSEN_COLOR_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Color,
        },
    ]
}

pub(super) fn recipient_capture(recipient: EffectRecipient) -> Option<CaptureSpec> {
    match recipient {
        EffectRecipient::Source => Some(CaptureSpec {
            tag: TARGET_CAPTURE,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }),
        EffectRecipient::Target | EffectRecipient::AttachedObject => Some(CaptureSpec {
            tag: TARGET_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }),
        _ => None,
    }
}

pub(super) fn value_captures() -> [CaptureSpec; 2] {
    [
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
    ]
}

pub(super) fn source_attachment_keyword_effect_captures() -> Vec<CaptureSpec> {
    vec![CaptureSpec {
        tag: SOURCE_ATTACHMENT_KEYWORD_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    }]
}
