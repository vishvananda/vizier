//! Optional triggered rewards use the current viewer's battlefield handles.

use std::{collections::BTreeSet, num::NonZeroU32};

use vizier_core::ObjectId;
use vizier_magic::{
    AnalysisHandle, MagicEngine, ManaAbilityActivation, PaymentSelection,
    SemanticSelectedManaSource, TriggeredManaSelection, VisibleManaPaymentDecision,
    VisibleTriggeredManaSelection,
};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::super::{
    WireError, WireErrorKind, bounded, decode_ability_definition_id, decode_mana_kind,
    decode_mana_pick, encode_ability_definition_id, encode_mana_kind, encode_pick_combination,
    encode_pick_kind, required,
};

/// Encode the typed source from a recipient quote at its position in a Pay.
///
/// # Errors
/// Rejects an unbound source, invalid position or unsupported extra cost.
pub fn encode_prospective_mana_pick(
    source_index: u32,
    source: SemanticSelectedManaSource,
) -> Result<wire::ProspectiveManaSourcePick, WireError> {
    if source_index == 0
        || source.source.0 == 0
        || source.sacrifice.is_some()
        || source.counters_removed.is_some()
    {
        return Err(WireError::new(
            WireErrorKind::InvalidOfferParameters,
            "payment.prospective_sources",
        ));
    }
    Ok(wire::ProspectiveManaSourcePick {
        source_index,
        activation: Some(wire::ManaAbilityCommand {
            source: Some(core::ViewHandle {
                value: source.source.0,
            }),
            ability_ordinal: source.ability_ordinal,
            mana_kind: encode_pick_kind(source.mana_kind),
            mana_combination: encode_pick_combination(source.mana_kind),
            triggered_mana: None,
        }),
    })
}

/// Bind typed prospective sources after binding the decision's issued offers.
///
/// The host supplies its accepted view and handle resolver. The engine
/// validates the merged source order against the same atomic payment prefix
/// used by recipient preparation.
///
/// # Errors
/// Rejects malformed or illegal sources, their elections and their placement
/// in the ordered payment. The prior selection is preserved on error.
pub fn bind_prospective_mana_payment(
    engine: &MagicEngine,
    payment: &VisibleManaPaymentDecision,
    selection: &mut PaymentSelection,
    drafts: Vec<wire::ProspectiveManaSourcePick>,
    resolve: impl Fn(u64) -> Option<ObjectId>,
) -> Result<(), WireError> {
    if drafts.is_empty() {
        return Ok(());
    }
    bounded(drafts.len(), "payment.prospective_sources")?;
    let invalid = || {
        WireError::new(
            WireErrorKind::InvalidOfferParameters,
            "payment.prospective_sources",
        )
    };
    let mut merged = selection.clone();
    let mut sources = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let activation = required(draft.activation, "payment.prospective_sources.activation")?;
        let source = required(activation.source, "payment.prospective_sources.source")?.value;
        let object = resolve(source).ok_or_else(invalid)?;
        if let Some(accepted) = activation.triggered_mana
            && merged
                .triggered_mana
                .insert(object, decode(accepted, &resolve, None)?)
                .is_some()
        {
            return Err(invalid());
        }
        sources.push((
            draft.source_index,
            SemanticSelectedManaSource {
                source: AnalysisHandle(source),
                ability_ordinal: activation.ability_ordinal,
                mana_kind: decode_mana_pick(activation.mana_kind, activation.mana_combination)?,
                counters_removed: None,
                sacrifice: None,
            },
        ));
    }
    engine
        .bind_prospective_mana_sources(payment, &mut merged, &sources, |handle| resolve(handle.0))
        .map_err(|_| invalid())?;
    *selection = merged;
    Ok(())
}

/// Bind an exact counter amount to each selected variable mana source.
///
/// # Errors
/// Rejects repeated or unknown offers, absent selections, and out-of-range amounts.
pub fn bind_payment_counter_payments(
    payment: &vizier_magic::VisibleManaPaymentDecision,
    selection: &mut vizier_magic::PaymentSelection,
    counters: Vec<wire::PaymentCounterSelection>,
    resolve: impl Fn(u64) -> Option<ObjectId>,
) -> Result<(), WireError> {
    let invalid = || WireError::new(WireErrorKind::InvalidDomain, "payment.counter_payments");
    bounded(counters.len(), "payment.counter_payments")?;
    for payment_choice in counters {
        let id = required(payment_choice.source, "payment.counter_payments.source")?.value;
        let offer = payment
            .sources
            .iter()
            .find(|offer| offer.id == id)
            .ok_or_else(invalid)?;
        let count = payment_choice.counters_removed;
        if offer
            .counter_payment_limit
            .is_none_or(|limit| count > limit)
        {
            return Err(invalid());
        }
        let source = offer.source.and_then(&resolve).ok_or_else(invalid)?;
        let selected = selection
            .sources
            .iter_mut()
            .find(|selected| {
                selected.source == source
                    && selected.ability_ordinal == offer.ability_ordinal
                    && selected.mana_kind == offer.mana_kind
            })
            .ok_or_else(invalid)?;
        if selected.counters_removed.replace(count).is_some() {
            return Err(invalid());
        }
    }
    Ok(())
}

pub(super) fn encode_command(
    activation: ManaAbilityActivation,
    accepted: Option<&[TriggeredManaSelection]>,
    project: &impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::ManaAbilityCommand, WireError> {
    Ok(wire::ManaAbilityCommand {
        source: Some(super::project_view_handle(
            activation.source,
            project,
            "command.mana.source",
        )?),
        ability_ordinal: activation.ability_ordinal,
        mana_kind: encode_pick_kind(activation.mana_kind),
        mana_combination: encode_pick_combination(activation.mana_kind),
        triggered_mana: accepted
            .map(|accepted| encode(accepted, project))
            .transpose()?,
    })
}

pub(in crate::wire) fn encode_option(
    value: &VisibleTriggeredManaSelection,
) -> wire::ManaTriggeredSelection {
    wire::ManaTriggeredSelection {
        source: Some(core::ViewHandle {
            value: value.source,
        }),
        ability: Some(encode_ability_definition_id(value.ability)),
        amount: value.amount.get(),
        produced_kind: value.produced_kind.map(encode_mana_kind),
    }
}

pub(in crate::wire) fn decode_options(
    values: Vec<wire::ManaTriggeredSelection>,
) -> Result<Vec<VisibleTriggeredManaSelection>, WireError> {
    bounded(values.len(), "mana.triggered")?;
    let mut distinct = BTreeSet::new();
    values
        .into_iter()
        .map(|value| {
            let source = required(value.source, "mana.triggered.source")?.value;
            if source == 0 {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "mana.triggered.source",
                ));
            }
            let ability = decode_ability_definition_id(value.ability, "mana.triggered.ability")?;
            let amount = NonZeroU32::new(value.amount).ok_or_else(|| {
                WireError::new(WireErrorKind::InvalidDomain, "mana.triggered.amount")
            })?;
            let produced_kind = value.produced_kind.map(decode_mana_kind).transpose()?;
            if !distinct.insert((source, ability, amount, produced_kind)) {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "mana.triggered",
                ));
            }
            Ok(VisibleTriggeredManaSelection {
                source,
                ability,
                amount,
                produced_kind,
            })
        })
        .collect()
}

fn encode(
    accepted: &[TriggeredManaSelection],
    project: &impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::ManaTriggeredSelections, WireError> {
    bounded(accepted.len(), "mana.triggered")?;
    let mut distinct = BTreeSet::new();
    let accepted = accepted
        .iter()
        .map(|value| {
            if !distinct.insert((value.source, value.ability)) {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "mana.triggered",
                ));
            }
            Ok(encode_option(&VisibleTriggeredManaSelection {
                source: super::project_view_handle(value.source, project, "mana.triggered.source")?
                    .value,
                ability: value.ability,
                amount: value.amount,
                produced_kind: value.produced_kind,
            }))
        })
        .collect::<Result<_, _>>()?;
    Ok(wire::ManaTriggeredSelections { accepted })
}

pub(in crate::wire) fn decode(
    value: wire::ManaTriggeredSelections,
    resolve: &impl Fn(u64) -> Option<ObjectId>,
    offered: Option<&[VisibleTriggeredManaSelection]>,
) -> Result<Vec<TriggeredManaSelection>, WireError> {
    let mut distinct = BTreeSet::new();
    decode_options(value.accepted)?
        .into_iter()
        .map(|value| {
            if !distinct.insert((value.source, value.ability))
                || offered.is_some_and(|options| !options.contains(&value))
            {
                return Err(WireError::new(
                    WireErrorKind::InvalidOfferParameters,
                    "mana.triggered",
                ));
            }
            Ok(TriggeredManaSelection {
                source: super::resolve_handle(value.source, resolve, "mana.triggered.source")?,
                ability: value.ability,
                amount: value.amount,
                produced_kind: value.produced_kind,
            })
        })
        .collect()
}

/// Binds each explicit reward to the exact mana-source offer chosen for this
/// payment. Empty selections retain an explicit decline.
///
/// # Errors
/// Rejects unseen, duplicate or unselected sources and unavailable amounts.
pub fn bind_payment_triggered_mana(
    payment: &vizier_magic::VisibleManaPaymentDecision,
    selection: &mut vizier_magic::PaymentSelection,
    values: Vec<wire::PaymentTriggeredManaSelection>,
    resolve: impl Fn(u64) -> Option<ObjectId>,
) -> Result<(), WireError> {
    bounded(values.len(), "payment.triggered_mana")?;
    let mut selected = vizier_magic::PaymentTriggeredMana::new();
    for value in values {
        let id = required(value.source, "payment.triggered_mana.source")?.value;
        let offer = payment
            .sources
            .iter()
            .find(|offer| offer.id == id)
            .ok_or_else(|| {
                WireError::new(WireErrorKind::StaleOffer, "payment.triggered_mana.source")
            })?;
        let source = offer.source.and_then(&resolve).ok_or_else(|| {
            WireError::new(
                WireErrorKind::UnknownHandle,
                "payment.triggered_mana.source",
            )
        })?;
        if !selection.sources.contains(&ManaAbilityActivation {
            source,
            ability_ordinal: offer.ability_ordinal,
            mana_kind: offer.mana_kind,
            sacrifice: None,
            counters_removed: None,
        }) || selected.contains_key(&source)
        {
            return Err(WireError::new(
                WireErrorKind::InvalidOfferParameters,
                "payment.triggered_mana.source",
            ));
        }
        let answer = required(value.selections, "payment.triggered_mana.selections")?;
        selected.insert(
            source,
            decode(answer, &resolve, Some(&offer.triggered_mana_options))?,
        );
    }
    selection.triggered_mana = selected;
    Ok(())
}
