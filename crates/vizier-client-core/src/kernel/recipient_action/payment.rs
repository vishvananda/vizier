//! Exact semantic selections become public offer IDs, never an engine `AutoPay`.
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use vizier_protocol::vizier::{analysis::v8 as action, mtg::v2 as mtg};

use super::{INVALID, KernelError, bounded, unique};
use crate::intent::{
    CounterManaInput, FloatingManaInput, ProspectiveManaInput, ProspectiveManaRewardInput,
};

pub(super) fn source_matches(offer: &mtg::ManaSourceOffer, source: &action::ManaAction) -> bool {
    source.source != 0
        && offer
            .source
            .as_ref()
            .is_some_and(|h| h.value == source.source)
        && offer.effect_handle.is_none()
        && offer.ability_ordinal == source.ordinal
        && offer.mana_kind == source.mana
        && offer.mana_combination == source.mana_combination
        && offer.sacrifice.as_ref().map(|object| object.value) == source.sacrifice
}

pub(super) struct PaymentOffers {
    pub ids: Vec<u64>,
    pub counters: Vec<CounterManaInput>,
    pub floating_assignments: Vec<FloatingManaInput>,
    pub prospective_sources: Vec<ProspectiveManaInput>,
}

pub(super) fn offers(
    request: &mtg::ManaPaymentRequest,
    selection: action::PaymentAction,
    battlefield: &[crate::model::RenderPermanent],
) -> Result<PaymentOffers, KernelError> {
    bounded(
        selection.sources.len()
            + selection.floating.len()
            + selection.sacrifices.len()
            + selection.special_sources.len(),
    )?;
    let mut offers = Vec::new();
    let mut counters = Vec::new();
    let mut prospective_sources = Vec::new();
    for (index, source) in selection.sources.into_iter().enumerate() {
        let mut matching = request
            .sources
            .iter()
            .filter(|offer| source_matches(offer, &source));
        let Some(offer) = matching.next() else {
            prospective_sources.push(prospective(index, source, battlefield)?);
            continue;
        };
        if matching.next().is_some() {
            return Err(INVALID);
        }
        let id = offer.offer_id.as_ref().ok_or(INVALID)?.value;
        match (offer.counter_payment_limit, source.counters_removed) {
            (Some(limit), Some(amount)) if amount <= limit => counters.push(CounterManaInput {
                source: id,
                counters_removed: amount,
            }),
            (None, None) => {}
            (Some(_), _) | (None, Some(_)) => return Err(INVALID),
        }
        offers.push(id);
    }
    for effect in selection.special_sources {
        if effect == 0 {
            return Err(INVALID);
        }
        let offer = unique(
            request
                .sources
                .iter()
                .filter(|o| o.effect_handle == Some(effect)),
        )?;
        offers.push(offer.offer_id.as_ref().ok_or(INVALID)?.value);
    }
    // Semantic selections repeat a pool-unit index for each mana spent.
    // The public prompt instead names each available mana with its own offer,
    // even when several offers belong to the same multi-mana pool unit.
    let mut floating = BTreeMap::<u32, VecDeque<u64>>::new();
    let mut floating_ids = BTreeSet::new();
    for offer in &request.floating {
        let id = offer.offer_id.as_ref().ok_or(INVALID)?.value;
        if id == 0 || !floating_ids.insert(id) {
            return Err(INVALID);
        }
        floating.entry(offer.unit).or_default().push_back(id);
    }
    let picked_floating = selection
        .floating
        .into_iter()
        .map(|unit| {
            floating
                .get_mut(&unit)
                .and_then(VecDeque::pop_front)
                .ok_or(INVALID)
        })
        .collect::<Result<Vec<_>, _>>()?;
    offers.extend(picked_floating.iter().copied());
    let mut assigned = BTreeSet::new();
    let floating_assignments = selection
        .floating_assignments
        .into_iter()
        .map(|assignment| {
            let floating = *picked_floating
                .get(assignment.pick as usize)
                .ok_or(INVALID)?;
            if !assigned.insert(floating) {
                return Err(INVALID);
            }
            Ok(FloatingManaInput {
                floating,
                requirement: assignment.requirement,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut sacrificed = BTreeSet::new();
    for object in selection.sacrifices {
        if object == 0 || !sacrificed.insert(object) {
            return Err(INVALID);
        }
        let offer = unique(
            request
                .sacrifices
                .iter()
                .filter(|o| o.object.as_ref().is_some_and(|h| h.value == object)),
        )?;
        offers.push(offer.offer_id.as_ref().ok_or(INVALID)?.value);
    }
    Ok(PaymentOffers {
        ids: offers,
        counters,
        floating_assignments,
        prospective_sources,
    })
}

fn prospective(
    index: usize,
    source: action::ManaAction,
    battlefield: &[crate::model::RenderPermanent],
) -> Result<ProspectiveManaInput, KernelError> {
    if index == 0
        || source.counters_removed.is_some()
        || source.sacrifice.is_some()
        || !battlefield
            .iter()
            .any(|permanent| permanent.handle == source.source)
    {
        return Err(INVALID);
    }
    let triggered_mana = source
        .triggered_mana
        .map(|effects| {
            effects
                .accepted
                .into_iter()
                .map(|reward| {
                    Ok(ProspectiveManaRewardInput {
                        source: reward.source.ok_or(INVALID)?.value,
                        ability: reward.ability.ok_or(INVALID)?.value,
                        amount: reward.amount,
                        produced_kind: reward.produced_kind,
                    })
                })
                .collect::<Result<Vec<_>, KernelError>>()
        })
        .transpose()?;
    Ok(ProspectiveManaInput {
        source_index: u32::try_from(index).map_err(|_| INVALID)?,
        source: source.source,
        ability_ordinal: source.ordinal,
        mana_kind: source.mana,
        mana_combination: source.mana_combination,
        triggered_mana,
    })
}
