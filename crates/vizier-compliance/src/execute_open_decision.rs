//! Take over the choice that the engine waits for after a step.
//!
//! The engine holds the open decision and the runner keeps no copy of it, so
//! no path can lose a question and two questions cannot be open at once. A
//! `choose` or cancel action reads it from the engine when it answers.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_magic::{MagicEngine, MagicOutcome, OpenDecision};

use super::{ActionStatus, ComplianceError, outcome::primitive_outcome, proto};

/// The status of a command: a committed one is suspended while the engine
/// waits for a choice that the command opened.
pub(super) fn taken_over(
    engine: &MagicEngine,
    outcome: &MagicOutcome,
) -> Result<ActionStatus, ComplianceError> {
    Ok(match primitive_outcome(outcome)? {
        ActionStatus::Committed if engine.open_decision().is_some() => ActionStatus::Suspended,
        status @ (ActionStatus::Committed
        | ActionStatus::Suspended
        | ActionStatus::Cancelled
        | ActionStatus::Rejected(_)) => status,
    })
}

/// As [`taken_over`], for an answer to a choice. A script may end on an answer
/// that commits and leaves a further question open, to observe that state.
/// Targets are the exception: they are announced before the script can end.
pub(super) fn answered(
    engine: &MagicEngine,
    outcome: &MagicOutcome,
    next: Option<&proto::action::Kind>,
) -> Result<ActionStatus, ComplianceError> {
    if next.is_none()
        && matches!(outcome, MagicOutcome::Committed(_))
        && !matches!(engine.open_decision(), Some(OpenDecision::Targets(_)))
    {
        return taken_over(engine, outcome);
    }
    waiting(engine, outcome, next)
}

/// As [`taken_over`], for a step after which the script must answer a choice
/// that is still open.
pub(super) fn waiting(
    engine: &MagicEngine,
    outcome: &MagicOutcome,
    next: Option<&proto::action::Kind>,
) -> Result<ActionStatus, ComplianceError> {
    let status = taken_over(engine, outcome)?;
    if matches!(status, ActionStatus::Suspended) {
        require_answer(engine, next)?;
    }
    Ok(status)
}

/// Whether the engine waits for a choice.
///
/// # Errors
/// Refuses a script whose next action cannot answer it.
pub(super) fn require_answer(
    engine: &MagicEngine,
    next: Option<&proto::action::Kind>,
) -> Result<bool, ComplianceError> {
    let Some(open) = engine.open_decision() else {
        return Ok(false);
    };
    if let Some(kind) = unanswered(&open, next) {
        return Err(ComplianceError::invalid(format!(
            "committed command opened {kind} with no following choice action"
        )));
    }
    Ok(true)
}

/// The kind of `open` when `next` is no action that answers it.
fn unanswered(open: &OpenDecision, next: Option<&proto::action::Kind>) -> Option<&'static str> {
    use proto::action::Kind;
    // A concession interrupts a choice, and a runner directive observes it.
    if matches!(next, Some(Kind::Concede(_) | Kind::Runner(_))) {
        return None;
    }
    let chooses = matches!(next, Some(Kind::Choose(_)));
    let cancels = matches!(next, Some(Kind::CancelDecision(_)));
    let (kind, answers) = match open {
        OpenDecision::Targets(_) => ("targets", chooses || cancels),
        OpenDecision::Modes(_) => ("a mode choice", chooses),
        OpenDecision::Variables(_) => (
            "a variable choice",
            chooses || cancels || matches!(next, Some(Kind::ChooseVariables(_))),
        ),
        OpenDecision::ObjectChoice(_) => (
            "an object choice",
            chooses || cancels || matches!(next, Some(Kind::ChoosePayment(_))),
        ),
        OpenDecision::ObjectGroup(_) => ("an object group", chooses || cancels),
        OpenDecision::TapState(_) => ("a tap-state choice", chooses || cancels),
        OpenDecision::BasicLandType(_) => ("a basic-land-type choice", chooses),
        OpenDecision::TextWord(_) => ("a text-word choice", chooses),
        OpenDecision::ManaAbility(_) => ("a mana ability choice", chooses),
        OpenDecision::DamageOrder(_) => ("a damage replacement choice", chooses),
        OpenDecision::Replacement(_) => ("a replacement choice", chooses),
        OpenDecision::Proliferate(_) => ("proliferate", chooses),
        OpenDecision::Venture(_) => ("a venture choice", chooses),
        OpenDecision::Component(_) => ("a component choice", chooses),
        OpenDecision::DiscardPlacement(_) => ("a discard placement", chooses),
        // Automatic mana selection cannot choose a permanent to give up
        // for a resolving ability. The player must answer or decline.
        OpenDecision::Payment(payment)
            if next.is_none()
                && !payment.sacrifices.is_empty()
                && matches!(
                    payment.subject,
                    vizier_magic::PaymentSubject::ResolutionAbility(_)
                ) =>
        {
            ("a sacrifice payment", false)
        }
        // The runner pays a payment that the script does not pay. A scalar
        // question and a trigger order wait for the line that answers them.
        OpenDecision::Payment(_) | OpenDecision::Value(_) | OpenDecision::TriggerOrder(_) => {
            return None;
        }
    };
    (!answers).then_some(kind)
}
