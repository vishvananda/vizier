//! Explain newly eligible mana sources in the accepted root's identities.

use std::collections::BTreeMap;
use vizier_core::PlayerId;

use super::{
    PaymentPosition, SemanticSelectedManaSource, SimulationAction, SimulationActionKind,
    SimulationError,
};
use crate::{AnalysisHandle, MagicView, ManaAbilityActivation, VisibleManaPaymentDecision};

pub(super) fn after_prefix(
    root: &PaymentPosition,
    staged: &PaymentPosition,
    view: &MagicView,
) -> Result<Vec<SemanticSelectedManaSource>, SimulationError> {
    if !root.engine().pack.has_counted_mana_conditions() {
        return Ok(Vec::new());
    }
    let payment = view
        .payment
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    let visible = view
        .battlefield
        .iter()
        .filter_map(|row| {
            let handle = AnalysisHandle(row.handle);
            Some((*root.root_bindings().get(&handle)?, handle))
        })
        .collect::<BTreeMap<_, _>>();
    let sources = crate::game::payment::prospective_counted_sources(staged.engine())
        .filter_map(|source| {
            let candidate = SemanticSelectedManaSource {
                source: *visible.get(&source.source)?,
                ability_ordinal: source.ability_ordinal,
                mana_kind: source.mana_kind,
                counters_removed: None,
                sacrifice: None,
            };
            (!issued(payment, candidate)).then_some(candidate)
        })
        .collect::<Vec<_>>();
    if sources.len() > 1024 {
        return Err(SimulationError::WorkBudget);
    }
    Ok(sources)
}

pub(super) fn insert(
    root: &PaymentPosition,
    view: &MagicView,
    actions: &mut Vec<SimulationAction>,
    prospective: &[(u32, SemanticSelectedManaSource)],
) -> Result<usize, SimulationError> {
    let invalid = SimulationError::InvalidAction;
    let payment = view.payment.as_ref().ok_or(invalid)?;
    let first_source = actions.partition_point(|action| {
        matches!(
            action.kind,
            SimulationActionKind::SacrificeForPayment(_)
                | SimulationActionKind::RemoveCounterForPayment(_)
                | SimulationActionKind::PaySpecial(_)
        )
    });
    let mut count = actions[first_source..]
        .iter()
        .take_while(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
        .count();
    if !prospective.windows(2).all(|pair| pair[0].0 < pair[1].0) {
        return Err(invalid);
    }
    for &(index, draft) in prospective {
        let index = usize::try_from(index).map_err(|_| invalid)?;
        if index == 0
            || index > count
            || issued(payment, draft)
            || !view
                .battlefield
                .iter()
                .any(|row| row.handle == draft.source.0)
        {
            return Err(invalid);
        }
        let activation = ManaAbilityActivation {
            source: *root.root_bindings().get(&draft.source).ok_or(invalid)?,
            ability_ordinal: draft.ability_ordinal,
            mana_kind: draft.mana_kind,
            counters_removed: draft.counters_removed,
            sacrifice: draft
                .sacrifice
                .map(|id| root.root_bindings().get(&id).copied().ok_or(invalid))
                .transpose()?,
        };
        if !crate::game::payment::is_prospective_counted_source(root.engine(), activation) {
            return Err(invalid);
        }
        actions.insert(first_source + index, action(view.viewer, draft));
        count += 1;
    }
    Ok(first_source + count)
}

pub(super) fn action(player: PlayerId, draft: SemanticSelectedManaSource) -> SimulationAction {
    SimulationAction {
        player,
        kind: SimulationActionKind::PaySource {
            source: draft.source,
            ordinal: draft.ability_ordinal,
            mana: draft.mana_kind,
            sacrifice: None,
            counters_removed: None,
            accepted: None,
        },
    }
}

fn issued(payment: &VisibleManaPaymentDecision, draft: SemanticSelectedManaSource) -> bool {
    payment.sources.iter().any(|offer| {
        offer.source == Some(draft.source.0)
            && offer.ability_ordinal == draft.ability_ordinal
            && offer.mana_kind == draft.mana_kind
            && offer.sacrifice.is_none()
    })
}
