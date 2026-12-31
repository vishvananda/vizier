//! Energy is a repeatable casting cost, paid atomically with the spell's costs.
use super::{CastingCost, InFlightSubject, MagicEngine};
use crate::state::{MagicEventKind, StackChoices};
use vizier_core::PlayerId;

pub(in crate::game) fn plan(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
    prior: &[MagicEventKind],
) -> Option<Vec<MagicEventKind>> {
    let mut quantities = Vec::new();
    for (id, count) in choices.replicate_payments() {
        if *count == 0 || *count > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return None;
        }
        if let CastingCost::Energy(each) = super::cost(engine, subject, *id)? {
            if each == 0 {
                return None;
            }
            quantities.push(u64::from(each).checked_mul(u64::from(*count))?);
        }
    }
    if quantities.is_empty() {
        return Some(Vec::new());
    }
    super::super::player_counter_cost::plan(
        engine,
        player,
        vizier_content_magic::CounterKind::Energy,
        &quantities,
        prior,
    )
}

#[cfg(test)]
#[path = "replicate_energy_tests.rs"]
pub(in crate::game) mod tests;
