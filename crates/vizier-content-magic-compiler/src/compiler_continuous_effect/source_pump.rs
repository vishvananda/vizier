use vizier_rules::{ContributionKind, Program};

use super::{
    captured_power_toughness_contribution_for_recipient, recipient_capture, value_captures,
};
use crate::EffectRecipient;

pub(crate) fn source_pump_contribution() -> Program {
    captured_power_toughness_contribution_for_recipient(
        ContributionKind::ModifyPowerToughness,
        EffectRecipient::Source,
    )
    .expect("source is a characteristic recipient")
}

pub(crate) fn source_pump_captures() -> Vec<vizier_rules::CaptureSpec> {
    vec![recipient_capture(EffectRecipient::Source).expect("source capture")]
        .into_iter()
        .chain(value_captures())
        .collect()
}
