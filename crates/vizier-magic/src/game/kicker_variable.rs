//! "Kicker {X}": the election of the kicker announces its X (rules 601.2b and
//! 702.33a). The election stands in the payment, so the announcement goes back
//! to its variable stage and then returns to the payment.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::CheckedI64;

use super::command::faulted;
use super::in_flight::{InFlightStage, InFlightSubject};
use super::{EngineFault, MagicEngine, MagicOutcome, PendingVariable};
use crate::state::{StackChoices, VariableId};

/// Whether the cost of the kicker that the player elects has an X. A spell
/// whose form is the election asks it with the form.
pub(super) fn is_variable(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    let InFlightSubject::Cast(object) = subject else {
        return false;
    };
    !super::casting_branch::kicks(engine, subject)
        && engine
            .card_definition(object)
            .and_then(|definition| engine.pack.default_face(definition))
            .and_then(|face| face.kicker_cost)
            .is_some_and(|cost| engine.pack.cost_contains_x(cost.mana_cost))
}

/// Whether the choices elect the kicker and still lack its X.
pub(super) fn awaits(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> bool {
    choices.times_kicked > 0
        && !choices.variables.contains_key(&VariableId(0))
        && is_variable(engine, subject)
}

/// The elected kicker has its X, and no other X is announced.
pub(super) fn valid(choices: &StackChoices) -> bool {
    choices.variables.len() == 1
        && choices
            .variables
            .get(&VariableId(0))
            .is_some_and(|value| *value >= CheckedI64::ZERO)
}

/// Ask X, with the choices of the payment in flight.
pub(super) fn ask(engine: &mut MagicEngine, range: PendingVariable) -> MagicOutcome {
    let Some(in_flight) = engine.in_flight.as_mut() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let InFlightStage::Payment(choices) = &in_flight.stage else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let choices = choices.clone();
    if let Err(error) = in_flight.begin_variables(vec![range], choices) {
        return faulted(error);
    }
    engine.pending_variable_decision().map_or_else(
        || faulted(EngineFault::InvalidInFlightCursor),
        MagicOutcome::SuspendedVariables,
    )
}

/// Go back to the payment with X.
pub(super) fn resume_payment(engine: &mut MagicEngine, choices: StackChoices) -> MagicOutcome {
    let Some(in_flight) = engine.in_flight.as_mut() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if let Err(error) = in_flight.begin_payment(choices) {
        return faulted(error);
    }
    engine.pending_payment().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}
