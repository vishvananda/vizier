//! Private assist election and contribution codec.
#![forbid(clippy::wildcard_enum_match_arm)]
#[allow(
    clippy::wildcard_imports,
    reason = "private codec shard shares bounded checkpoint helpers"
)]
use super::*;

pub(super) fn encode(value: &vizier_magic::AssistProgress) -> private::InFlightAssist {
    private::InFlightAssist {
        caster: Some(super::encode_player(value.caster)),
        assistant: Some(super::encode_player(value.assistant)),
        mana_windows: value
            .mana_windows
            .as_ref()
            .map(|windows| private::StoredAssistManaWindows {
                assistant: windows.assistant.as_deref().map(encode_window),
                caster: windows.caster.as_deref().map(encode_window),
            }),
        contribution: value.contribution.as_ref().map(|c| {
            super::payment::encode_stored_payment(
                vizier_core::DecisionId(0),
                vizier_core::StateRevision(0),
                &vizier_magic::ManaPaymentChoice::Contribute {
                    amount: c.amount,
                    payment: c.payment.clone(),
                },
            )
        }),
    }
}
pub(super) fn decode(
    value: private::InFlightAssist,
) -> Result<vizier_magic::AssistProgress, WireError> {
    let contribution = value
        .contribution
        .map(super::payment::decode_stored_payment)
        .transpose()?
        .map(|choice| match choice {
            vizier_magic::ManaPaymentChoice::Contribute { amount, payment } => {
                Ok(vizier_magic::AssistContribution { amount, payment })
            }
            vizier_magic::ManaPaymentChoice::Assist { .. }
            | vizier_magic::ManaPaymentChoice::Pay(_)
            | vizier_magic::ManaPaymentChoice::AutoPay { .. }
            | vizier_magic::ManaPaymentChoice::Kick
            | vizier_magic::ManaPaymentChoice::KickSecond
            | vizier_magic::ManaPaymentChoice::Bargain
            | vizier_magic::ManaPaymentChoice::Buyback
            | vizier_magic::ManaPaymentChoice::Splice { .. }
            | vizier_magic::ManaPaymentChoice::PayLife
            | vizier_magic::ManaPaymentChoice::Replicate { .. }
            | vizier_magic::ManaPaymentChoice::Teamwork
            | vizier_magic::ManaPaymentChoice::Cancel => Err(WireError::new(
                super::WireErrorKind::InvalidDomain,
                "assist.contribution",
            )),
        })
        .transpose()?;
    Ok(vizier_magic::AssistProgress {
        caster: super::decode_player(super::required(value.caster, "assist.caster")?),
        assistant: super::decode_player(super::required(value.assistant, "assist.assistant")?),
        contribution,
        mana_windows: value
            .mana_windows
            .map(|windows| {
                Ok::<_, WireError>(vizier_magic::AssistManaWindows {
                    assistant: windows.assistant.map(decode_window).transpose()?,
                    caster: windows.caster.map(decode_window).transpose()?,
                })
            })
            .transpose()?,
    })
}

fn encode_window(
    sources: &[vizier_magic::ManaAbilityActivation],
) -> private::StoredAssistManaWindow {
    private::StoredAssistManaWindow {
        sources: sources
            .iter()
            .copied()
            .map(super::encode_mana_activation)
            .collect(),
    }
}

fn decode_window(
    window: private::StoredAssistManaWindow,
) -> Result<Vec<vizier_magic::ManaAbilityActivation>, WireError> {
    if window.sources.len() > 32 {
        return Err(WireError::new(
            super::WireErrorKind::OutOfRange,
            "assist.mana_windows.sources",
        ));
    }
    window
        .sources
        .into_iter()
        .map(|activation| super::decode_mana_activation(&activation))
        .collect()
}
