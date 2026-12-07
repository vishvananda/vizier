//! Prefix quotes count selected evidence separately from still-unselected taxes.
use super::{AdditionalCostDefinition, MagicEngine, PlayerId, StackChoices};
use crate::game::in_flight::InFlightSubject;

pub(super) fn quoted(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    costs: &[AdditionalCostDefinition],
    choices: &StackChoices,
) -> Option<usize> {
    if matches!(costs, [AdditionalCostDefinition::CollectEvidence(_)]) {
        Some(super::super::evidence::prefix_count(
            engine, player, choices,
        ))
    } else {
        super::super::additional_cost_object_choice_count(
            costs,
            choices,
            engine.static_sacrifice_count(subject),
        )
    }
}
