//! The payment of the common planner, for a walk that its bounds stopped
//! before any payment. The walk follows those sources in their order, so both
//! boundaries make the same payment.

use super::super::recipient_payment_budget::Budget;
use super::super::{PaymentPosition, SimulationAction, SimulationActionKind};
use crate::game::{ManaAbilityActivation, PaymentPart, in_flight::InFlightStage};

/// The steps of one guided walk: its sources, its payment and its triggers.
const GUIDED_NODES: u32 = 128;

pub(super) struct Guide(Vec<ManaAbilityActivation>);

impl Guide {
    /// The sources that automatic payment adds to the payment in flight, with
    /// the allowance of one walk along them.
    pub(super) fn begin(
        selected: &PaymentPosition,
        budget: &mut Budget,
        candidates: usize,
    ) -> Option<Self> {
        if budget
            .limits
            .deadline
            .is_some_and(crate::bot_search::Deadline::passed)
        {
            return None;
        }
        let engine = selected.engine();
        let cursor = engine.in_flight.as_ref()?;
        let InFlightStage::Payment(choices) = &cursor.stage else {
            return None;
        };
        let alternatives = crate::game::payment_requirement::alternatives_for_subject(
            engine,
            cursor.subject,
            choices,
        )?;
        let sources = engine.automatic_payment_sources(
            cursor.decision_player,
            cursor.subject,
            choices,
            &alternatives,
        )?;
        budget.limits.nodes = budget.nodes.saturating_add(GUIDED_NODES);
        budget.limits.candidates = candidates.saturating_add(1);
        Some(Self(
            sources
                .into_iter()
                .filter(|source| !cursor.activated_mana_abilities.contains(source))
                .collect(),
        ))
    }

    /// Keeps the next step of the walk: the first source that `parts` does not
    /// hold yet, or else the payment itself.
    pub(super) fn follow(
        &self,
        position: &PaymentPosition,
        parts: &[PaymentPart],
        actions: &mut Vec<SimulationAction>,
    ) {
        let pays = |part: &PaymentPart, wanted: &ManaAbilityActivation| {
            matches!(part, PaymentPart::Source(source)
                | PaymentPart::SourceWithRewards(source, _) if source == wanted)
        };
        let next = self
            .0
            .iter()
            .find(|wanted| !parts.iter().any(|part| pays(part, wanted)));
        let step = next.and_then(|wanted| {
            actions.iter().position(|action| {
                position
                    .payment_part(action)
                    .is_ok_and(|part| pays(&part, wanted))
            })
        });
        if let Some(step) = step {
            *actions = vec![actions.swap_remove(step)];
        } else {
            actions.retain(|action| {
                matches!(
                    action.kind,
                    SimulationActionKind::CommitPayment | SimulationActionKind::Pay(_)
                )
            });
        }
    }
}
