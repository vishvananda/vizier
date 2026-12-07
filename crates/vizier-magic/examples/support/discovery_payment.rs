//! Whole-payment planning for the discovery sweep and its exact replay.
use std::collections::{BTreeSet, VecDeque};
use vizier_magic::{
    CardPack, PaymentOutcomeScope, PaymentPlanningLimits, PlayerView, RecipientPaymentFactsSource,
    SimulationAction, plan_recipient_payment_with_picks, prepare_recipient_payment_prefix,
};

/// The sweep's whole-payment plan for the actor's `view`.
pub struct PlannedPayment {
    /// The one whole payment, or `None` when nothing pays and the payment is declined.
    pub action: Option<SimulationAction>,
    pub truncated: bool,
}

/// Plan the actor's payment exactly as the sweep does; replay reruns it from the recorded view.
pub fn plan_payment(
    pack: &CardPack,
    view: &PlayerView,
    seed: [u8; 32],
    work: u32,
) -> Result<PlannedPayment, vizier_magic::SimulationError> {
    let source = RecipientPaymentFactsSource;
    let request = view.recipient().search_request(&source, &[], 1, seed);
    let payment_view = view.view();
    let visible_payment = payment_view
        .payment
        .as_ref()
        .ok_or(vizier_magic::SimulationError::InvalidAction)?;
    let sacrifice_offers = visible_payment
        .sacrifices
        .iter()
        .map(|offer| offer.id)
        .collect::<BTreeSet<_>>();
    let limits = PaymentPlanningLimits {
        nodes: 256,
        candidates: 8,
        work_per_transition: work,
        max_rules_work: u64::from(work),
        deadline: None,
        outcome_scope: PaymentOutcomeScope::CostBoundary,
    };
    let mut prefixes = VecDeque::from([Vec::new()]);
    let mut visited = BTreeSet::from([Vec::new()]);
    let mut explored = 0_u32;
    let mut truncated = false;
    while let Some(selected) = prefixes.pop_front() {
        if explored >= limits.nodes {
            return Err(vizier_magic::SimulationError::WorkBudget);
        }
        explored += 1;
        // Prefix previews enumerate additional object costs. A whole payment
        // needs no preview when the decision has no such offers; in particular,
        // cast-back payments are supported by the planner but not that preview.
        let prefix = if sacrifice_offers.is_empty() {
            None
        } else {
            Some(prepare_recipient_payment_prefix(
                pack,
                &request,
                payment_view,
                &selected,
                limits,
            )?)
        };
        if prefix
            .as_ref()
            .is_none_or(|prefix| prefix.selected.additional_costs_complete)
        {
            let payment =
                plan_recipient_payment_with_picks(pack, &request, payment_view, &selected, limits)?;
            if let Some(plan) = payment.plan {
                let [action] = plan.decision.steps.as_slice() else {
                    return Err(vizier_magic::SimulationError::InvalidAction);
                };
                return Ok(PlannedPayment {
                    action: Some(action.clone()),
                    truncated: payment.truncated,
                });
            }
            truncated |= payment.truncated;
            continue;
        }
        for pick in prefix.into_iter().flat_map(|prefix| prefix.next) {
            if !sacrifice_offers.contains(&pick.offer_id)
                || pick.quote.is_err()
                || selected.contains(&pick.offer_id)
            {
                continue;
            }
            let mut extended = selected.clone();
            extended.push(pick.offer_id);
            if visited.insert(extended.clone()) {
                prefixes.push_back(extended);
            }
        }
    }
    if truncated {
        return Err(vizier_magic::SimulationError::WorkBudget);
    }
    Ok(PlannedPayment {
        action: None,
        truncated: false,
    })
}
