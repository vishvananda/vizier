//! Lock the selected casting form before computing and announcing X.
use super::command::{faulted, rejected};
use super::{
    CommandRejection, MagicCommandMeta, MagicEngine, MagicOutcome, PendingVariableDecision,
    in_flight::InFlightSubject,
};
use crate::state::StackChoices;

pub(super) fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    choices: StackChoices,
) -> MagicOutcome {
    let range = if choices.casualty_paid.is_paid()
        && super::casualty_variable::is_variable(engine, subject)
    {
        super::casualty_variable::variable_range(engine, meta.player, subject)
    } else if super::casting_form::selected_cost(engine, subject, &choices).is_some() {
        super::casting_form::variable_range(engine, subject, meta.player, &choices)
    } else {
        engine.payable_variable_range(meta.player, subject)
    };
    let variable = match range {
        Ok(Some(value)) => value,
        Ok(None) => return rejected(CommandRejection::CannotPay),
        Err(error) => return faulted(error),
    };
    let variables = vec![variable];
    let transition = engine
        .in_flight
        .as_mut()
        .expect("mode transaction")
        .begin_variables(variables.clone(), choices);
    match transition {
        Ok(()) => {
            let current = engine.in_flight.as_ref().expect("variable transaction");
            MagicOutcome::SuspendedVariables(PendingVariableDecision {
                id: current.decision,
                player: meta.player,
                authority: engine
                    .decision_authority(meta.player)
                    .expect("validated decision subject"),
                spell: subject.object(),
                expected_revision: current.decision_revision,
                variables,
            })
        }
        Err(error) => faulted(error),
    }
}
