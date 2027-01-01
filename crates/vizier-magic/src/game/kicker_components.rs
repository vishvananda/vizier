//! A kicker cost that is a payment component rather than mana (rules 702.33a
//! and 601.2b). The face holds the components; a kicked cast pays them with
//! its other additional costs.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::MagicEngine;
use super::in_flight::InFlightSubject;
use crate::state::StackChoices;
use vizier_content_magic::AdditionalCostDefinition;
use vizier_core::PlayerId;

/// The components of the face that the kicker election reads.
fn components(engine: &MagicEngine, subject: InFlightSubject) -> &[AdditionalCostDefinition] {
    let InFlightSubject::Cast(object) = subject else {
        return &[];
    };
    engine
        .card_definition(object)
        .and_then(|card| engine.pack.default_face(card))
        .map_or(&[], |face| face.kicker_additional_costs.as_slice())
}

/// Adds the components of a kicked cast to its cost list.
pub(super) fn append(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
    costs: &mut Vec<AdditionalCostDefinition>,
) {
    if choices.first_kicks() > 0 {
        costs.extend_from_slice(components(engine, subject));
    }
}

/// A player announces the kicker only if its components can be paid
/// (rule 601.2h). The election precedes every object choice.
pub(super) fn can_elect(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> bool {
    // The form of the spell was the election.
    if super::casting_branch::kicks(engine, subject)
        || super::kicker_variable::counts_targets(engine, subject)
    {
        return false;
    }
    if components(engine, subject).is_empty() {
        return true;
    }
    if !choices.ordered_objects.is_empty() {
        return false;
    }
    let mut elected = choices.clone();
    elected.times_kicked = 1;
    engine.additional_costs_have_completion(player, subject, &elected)
}

/// A player announces the second kicker once, where the card prints one. It
/// has no component but mana.
pub(super) fn can_elect_second(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> bool {
    let InFlightSubject::Cast(object) = subject else {
        return false;
    };
    choices.second_kicker == crate::state::SecondKickerPayment::Unpaid
        && !super::casting_branch::kicks(engine, subject)
        && engine
            .card_definition(object)
            .and_then(|definition| engine.pack.default_face(definition))
            .is_some_and(|face| face.kicker_cost.is_some_and(|cost| cost.second.is_some()))
}
