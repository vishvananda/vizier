use vizier_magic::MagicOutcome;

use super::{ActionStatus, ComplianceError, proto};

pub(super) fn action_outcome(
    index: usize,
    result: super::proto::ActionResult,
    reason: Option<String>,
) -> super::proto::ActionOutcome {
    super::proto::ActionOutcome {
        action_index: u32::try_from(index).unwrap_or(u32::MAX),
        result: result.into(),
        reason,
    }
}

/// As [`outcome_status`], for a command that may suspend for a further choice.
pub(super) fn primitive_outcome(outcome: &MagicOutcome) -> Result<ActionStatus, ComplianceError> {
    match outcome {
        MagicOutcome::Suspended(_)
        | MagicOutcome::SuspendedValueChoice(_)
        | MagicOutcome::SuspendedModes(_)
        | MagicOutcome::SuspendedVariables(_)
        | MagicOutcome::SuspendedObjectChoice(_)
        | MagicOutcome::SuspendedTapState(_)
        | MagicOutcome::SuspendedBasicLandType(_)
        | MagicOutcome::SuspendedTextWord(_)
        | MagicOutcome::SuspendedManaAbility(_)
        | MagicOutcome::SuspendedPayment(_)
        | MagicOutcome::SuspendedReplacement(_)
        | MagicOutcome::SuspendedDamageOrder(_)
        | MagicOutcome::SuspendedObjectGroup(_)
        | MagicOutcome::SuspendedVenture(_)
        | MagicOutcome::SuspendedProliferate(_)
        | MagicOutcome::SuspendedComponent(_)
        | MagicOutcome::SuspendedDiscardPlacement(_) => Ok(ActionStatus::Suspended),
        MagicOutcome::Committed(_)
        | MagicOutcome::DecisionAborted
        | MagicOutcome::Rejected(_)
        | MagicOutcome::Faulted(_)
        | MagicOutcome::WorkYield(_) => outcome_status(outcome),
    }
}

pub(crate) fn outcome_status(outcome: &MagicOutcome) -> Result<ActionStatus, ComplianceError> {
    match outcome {
        MagicOutcome::Committed(_) => Ok(ActionStatus::Committed),
        MagicOutcome::DecisionAborted => Ok(ActionStatus::Cancelled),
        MagicOutcome::Rejected(reason) => Ok(ActionStatus::Rejected(format!("{reason}"))),
        MagicOutcome::Faulted(error) => {
            Err(ComplianceError::fault(format!("engine fault: {error}")))
        }
        MagicOutcome::WorkYield(_) => Err(ComplianceError::fault(
            "engine submit exposed internal work yield",
        )),
        MagicOutcome::SuspendedValueChoice(_)
        | MagicOutcome::SuspendedModes(_)
        | MagicOutcome::SuspendedVariables(_)
        | MagicOutcome::Suspended(_)
        | MagicOutcome::SuspendedObjectChoice(_)
        | MagicOutcome::SuspendedTapState(_)
        | MagicOutcome::SuspendedBasicLandType(_)
        | MagicOutcome::SuspendedTextWord(_)
        | MagicOutcome::SuspendedManaAbility(_)
        | MagicOutcome::SuspendedDamageOrder(_)
        | MagicOutcome::SuspendedPayment(_)
        | MagicOutcome::SuspendedReplacement(_)
        | MagicOutcome::SuspendedObjectGroup(_)
        | MagicOutcome::SuspendedVenture(_)
        | MagicOutcome::SuspendedProliferate(_)
        | MagicOutcome::SuspendedComponent(_)
        | MagicOutcome::SuspendedDiscardPlacement(_) => Err(ComplianceError::invalid(
            "action omitted a required decision response",
        )),
    }
}

pub(super) fn committed(outcome: &MagicOutcome) -> Result<(), ComplianceError> {
    match outcome_status(outcome)? {
        ActionStatus::Committed => Ok(()),
        ActionStatus::Suspended => Err(ComplianceError::fault(
            "automatic command unexpectedly suspended",
        )),
        ActionStatus::Cancelled => Err(ComplianceError::fault(
            "automatic production command was cancelled",
        )),
        ActionStatus::Rejected(reason) => Err(ComplianceError::fault(format!(
            "automatic production command was rejected: {reason}"
        ))),
    }
}

pub(super) fn terminal_replay_covers_fixture(
    has_setup_batches: bool,
    actions: &[proto::Action],
) -> bool {
    !has_setup_batches
        && matches!(
            actions.last().and_then(|action| action.kind.as_ref()),
            Some(proto::action::Kind::Runner(proto::RunnerDirective {
                kind: Some(proto::runner_directive::Kind::AssertReplay(true)),
            }))
        )
}
