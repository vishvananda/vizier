//! Payment options use graph handles and ordered offer IDs, never labels.

use crate::{
    MagicView, PlayerViewError, SemanticObjectReference, SemanticPendingPayment,
    SemanticReferenceGraph, VisibleManaPaymentDecision,
};

use PlayerViewError::InconsistentFact as Wrong;

pub(super) fn validate(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    match (&view.payment, &graph.pending_payment) {
        (None, None) => Ok(()),
        (Some(visible), Some(pending)) => {
            if visible.subject != pending.decision_player {
                return Err(Wrong("decision.payment.subject"));
            }
            if visible.authority != graph.viewer
                || visible.cancelable != pending.cancelable
                || !visible.remaining.iter().copied().eq(pending
                    .remaining
                    .iter()
                    .map(crate::game::projection::project_requirement))
                || visible.auto_pay_available
                || !visible.suggested_sources.is_empty()
                || !sources_match(visible, pending)
                || !sacrifices_match(visible, pending)
                || !floating_match(visible, pending, graph)
            {
                return Err(Wrong("decision.payment.options"));
            }
            Ok(())
        }
        (Some(_), None) => Err(Wrong("decision.payment.continuation")),
        (None, Some(_)) => Err(Wrong("decision.payment.missing")),
    }
}

fn sources_match(visible: &VisibleManaPaymentDecision, pending: &SemanticPendingPayment) -> bool {
    let normal = pending.offered_sources.len();
    if visible.sources.len() != normal + pending.offered_special_sources.len() {
        return false;
    }
    visible.sources[..normal]
        .iter()
        .zip(&pending.offered_sources)
        .enumerate()
        .all(|(index, (source, bound))| {
            Some(source.id) == offer_id(visible.revision.0, index, 1)
                && source.source == Some(bound.source.0)
                && source.effect_handle.is_none()
                && source.special_source.is_none()
                && source.ability_ordinal == bound.ability_ordinal
                && source.mana_kind == bound.mana_kind
                && source.sacrifice == bound.sacrifice.map(|handle| handle.0)
        })
        && visible.sources[normal..]
            .iter()
            .zip(&pending.offered_special_sources)
            .enumerate()
            .all(|(index, (source, bound))| {
                Some(source.id) == offer_id(visible.revision.0, index, 250_001)
                    && source.source.is_none()
                    && source.effect_handle == Some(bound.effect)
                    && source.special_source.is_none()
                    && source.ability_ordinal == 0
                    && source.mana_kind == Some(bound.mana_kind.into())
                    && source.sacrifice.is_none()
            })
}

fn sacrifices_match(
    visible: &VisibleManaPaymentDecision,
    pending: &SemanticPendingPayment,
) -> bool {
    let objects = pending.offered_sacrifices.len();
    if visible.sacrifices.len() != objects + pending.offered_counters.len() {
        return false;
    }
    visible.sacrifices[..objects]
        .iter()
        .zip(&pending.offered_sacrifices)
        .enumerate()
        .all(|(index, (offer, bound))| {
            Some(offer.id) == offer_id(visible.revision.0, index, 500_001)
                && offer.object == bound.0
                && offer.counter.is_none()
        })
        && visible.sacrifices[objects..]
            .iter()
            .zip(&pending.offered_counters)
            .enumerate()
            .all(|(index, (offer, bound))| {
                Some(offer.id) == offer_id(visible.revision.0, index, 700_001)
                    && offer.object == bound.object.0
                    && offer.counter == Some(bound.kind)
            })
}

fn floating_match(
    visible: &VisibleManaPaymentDecision,
    pending: &SemanticPendingPayment,
    graph: &SemanticReferenceGraph,
) -> bool {
    let Some(pool) = graph
        .players
        .iter()
        .find(|player| player.id == pending.decision_player)
        .map(|player| &player.mana)
    else {
        return false;
    };
    let mut offered = visible.floating.iter();
    let mut position = 0_u64;
    for (index, mana) in pool.iter().enumerate() {
        let (Ok(unit), Ok(amount)) = (u32::try_from(index), u64::try_from(mana.amount.get()))
        else {
            return false;
        };
        let chosen = pending
            .selected_floating
            .iter()
            .filter(|selected| **selected == unit)
            .count() as u64;
        if chosen > amount {
            return false;
        }
        if pending.choosable_floating.contains(&unit) {
            let source = match mana.source {
                SemanticObjectReference::Present(handle) => Some(handle.0),
                SemanticObjectReference::Snapshot(_) => None,
            };
            for offset in chosen..amount {
                let Some(id) = position
                    .checked_add(offset)
                    .and_then(|offset| offset.checked_add(750_001))
                    .and_then(|offset| {
                        visible
                            .revision
                            .0
                            .checked_mul(1_000_000)?
                            .checked_add(offset)
                    })
                else {
                    return false;
                };
                if !offered.next().is_some_and(|offer| {
                    offer.id == id
                        && offer.unit == unit
                        && offer.kind == mana.kind
                        && offer.snow == mana.snow
                        && offer.source == source
                }) {
                    return false;
                }
            }
        }
        let Some(next) = position.checked_add(amount) else {
            return false;
        };
        position = next;
    }
    offered.next().is_none()
}

fn offer_id(revision: u64, index: usize, offset: u64) -> Option<u64> {
    revision
        .checked_mul(1_000_000)?
        .checked_add(offset)?
        .checked_add(u64::try_from(index).ok()?)
}
