//! Check the source and reason for a mana refusal from the chooser's view.

use cantrip_script::parse::{ActionStep, ScriptVerb, ZoneKind};
use vizier_compliance::ComplianceError;
use vizier_magic::{AnalysisHandle, RecipientPaymentFactsSource};

use super::super::{Result, card_handles, mana_kind, pick};
use super::{
    is_announcement, is_payment_tap, mana_source_ability_matches, payment_source_produces,
};

/// Check a delegated cast's private mana window, through the actual recipient.
pub(crate) fn controlled_mana_refusal(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    action: &ActionStep,
) -> Result<Option<bool>> {
    let Some(payment) = recipient.view().payment.as_ref() else {
        return Ok(None);
    };
    let graph = recipient.recipient().graph();
    if payment.subject.0 != action.bot as u32
        || payment.subject == payment.authority
        || action.verb != ScriptVerb::Activate
        || action.zone != Some(ZoneKind::Battlefield)
        || !is_announcement(
            graph
                .pending_payment
                .as_ref()
                .map(|payment| payment.subject),
        )
    {
        return Ok(None);
    }
    let name = action.card.as_deref().unwrap_or_default();
    let handles = card_handles(
        recipient,
        pack,
        payment.subject,
        ZoneKind::Battlefield,
        name,
    );
    let candidates = action.copy.map_or(handles.as_slice(), |copy| {
        pick(&handles, Some(copy)).map_or(&[][..], std::slice::from_ref)
    });
    if candidates.is_empty() {
        return Err(ComplianceError::invalid(
            "delegated mana refusal names no visible source",
        ));
    }
    let color = action.named("Color").and_then(mana_kind);
    let ability = action.named("Ability").map(str::to_ascii_lowercase);
    let offered = payment.sources.iter().any(|offer| {
        offer
            .source
            .is_some_and(|source| candidates.contains(&source))
            && offer.effect_handle.is_none()
            && !is_payment_tap(offer)
            && color.is_none_or(|color| payment_source_produces(offer, color))
            && ability.as_deref().is_none_or(|name| {
                mana_source_ability_matches(recipient, pack, &payment.sources, offer, name)
            })
    });
    if !offered && let Some(reason) = action.named("Mana") {
        if !reason.trim().eq_ignore_ascii_case("short")
            || ability.is_some()
            || (action.named("Color").is_some() && color.is_none())
        {
            return Err(ComplianceError::unsupported(
                "unsupported reason for delegated mana refusal",
            ));
        }
        let denied = vizier_magic::quote_controlled_mana_refusal(
            pack,
            &recipient
                .recipient()
                .search_request(&RecipientPaymentFactsSource, &[], 1, [0; 32]),
            &candidates
                .iter()
                .copied()
                .map(AnalysisHandle)
                .collect::<Vec<_>>(),
            color,
        )
        .map_err(|error| {
            ComplianceError::unsupported(format!("delegated mana quote: {error:?}"))
        })?;
        if !denied {
            return Err(ComplianceError::unsupported(
                "the delegated payment did not establish a mana spending refusal",
            ));
        }
    }
    Ok(Some(offered))
}
