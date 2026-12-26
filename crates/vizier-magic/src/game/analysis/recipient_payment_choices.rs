//! Payment-walk choices from the production domain, with explicit cost policy.
use super::{PaymentPosition, SimulationAction, SimulationActionKind, SimulationError};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AdditionalCosts {
    /// A manual completion may add mana, but must retain complete chosen costs.
    Selected,
    /// An independent provisional preview may explore object-cost alternatives.
    Provisional,
}

pub(super) fn choices(
    position: &PaymentPosition,
    steps: &[SimulationAction],
    policy: AdditionalCosts,
    life: u64,
) -> Result<(Vec<SimulationAction>, bool), SimulationError> {
    let context = position.context()?;
    let domain = super::simulation_actions::context_actions(
        &context,
        position.actor(),
        super::MAX_SIMULATION_ACTIONS,
    )?;
    let complete_costs = context
        .payment_costs_satisfied
        .ok_or(SimulationError::InvalidAction)?;
    let cost_waits_for_mana =
        crate::game::web_slinging::pending_return_waits_for_tap(position.engine())
            || crate::game::additional_cost::untap::pending_waits_for_mana(position.engine());
    let mut actions = domain
        .actions
        .into_iter()
        .filter(|action| {
            if policy == AdditionalCosts::Provisional
                && matches!(
                    action.kind,
                    SimulationActionKind::SacrificeForPayment(_)
                        | SimulationActionKind::RemoveCounterForPayment(_)
                )
            {
                true
            } else if complete_costs {
                matches!(
                    action.kind,
                    SimulationActionKind::PaySource { .. }
                        | SimulationActionKind::PaySpecial(_)
                        | SimulationActionKind::CommitPayment
                        | SimulationActionKind::Pay(_)
                )
            } else {
                cost_waits_for_mana
                    && matches!(
                        action.kind,
                        SimulationActionKind::PaySource { .. }
                            | SimulationActionKind::PaySpecial(_)
                    )
            }
        })
        .collect::<Vec<_>>();
    // Whole Pay stages object costs before effect mana, then ordinary sources.
    // Do not evaluate a source-then-effect prefix that commits another order.
    if steps
        .iter()
        .any(|step| matches!(step.kind, SimulationActionKind::PaySource { .. }))
    {
        actions.retain(|action| !matches!(action.kind, SimulationActionKind::PaySpecial(_)));
    }
    // No payment commits more life than the payer has (rule 119.4).
    let lacks_life = life > 0
        && position
            .engine()
            .player(position.actor())
            .is_none_or(|player| u64::try_from(player.life.get()).map_or(true, |has| has < life));
    if lacks_life {
        actions.retain(|action| {
            !matches!(
                action.kind,
                SimulationActionKind::CommitPayment | SimulationActionKind::Pay(_)
            )
        });
    }
    // A payable prefix needs no extra resource. Retain alternative prefixes,
    // since selected objects, costs and prevention can change their outcomes.
    if life == 0
        && actions.iter().any(|action| {
            matches!(
                action.kind,
                SimulationActionKind::CommitPayment | SimulationActionKind::Pay(_)
            )
        })
    {
        actions.retain(|action| {
            matches!(
                action.kind,
                SimulationActionKind::CommitPayment | SimulationActionKind::Pay(_)
            )
        });
    }
    let mut complete = domain.enumeration_complete;
    if steps.len() >= 32 {
        complete &= actions.iter().all(|action| {
            matches!(
                action.kind,
                SimulationActionKind::CommitPayment | SimulationActionKind::Pay(_)
            )
        });
        // The part bound does not forbid committing an already complete Pay.
        actions.retain(|action| {
            matches!(
                action.kind,
                SimulationActionKind::CommitPayment | SimulationActionKind::Pay(_)
            )
        });
    }
    Ok((actions, complete))
}
