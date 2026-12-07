use vizier_magic::MagicOutcome;

use super::{ActionStatus, ComplianceError, Driver, proto};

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

impl Driver {
    pub(super) fn primitive_outcome(
        &mut self,
        outcome: MagicOutcome,
    ) -> Result<ActionStatus, ComplianceError> {
        match outcome {
            MagicOutcome::Suspended(choice) => self.pending_target_choice = Some(choice),
            MagicOutcome::SuspendedValueChoice(choice) => self.pending_value = Some(choice),
            MagicOutcome::SuspendedModes(choice) => self.pending_modes = Some(choice),
            MagicOutcome::SuspendedVariables(choice) => self.pending_variables = Some(choice),
            MagicOutcome::SuspendedObjectChoice(choice) => {
                self.pending_object_choice = Some(choice);
            }
            MagicOutcome::SuspendedTapState(choice) => self.pending_tap_state = Some(choice),
            MagicOutcome::SuspendedBasicLandType(choice) => {
                self.pending_basic_land_type = Some(choice);
            }
            MagicOutcome::SuspendedTextWord(choice) => self.pending_text_word = Some(choice),
            MagicOutcome::SuspendedManaAbility(choice) => self.pending_mana_ability = Some(choice),
            MagicOutcome::SuspendedPayment(choice) => self.pending_payment = Some(choice),
            MagicOutcome::SuspendedReplacement(choice) => self.pending_replacement = Some(choice),
            MagicOutcome::SuspendedDamageOrder(choice) => self.pending_damage_order = Some(choice),
            MagicOutcome::SuspendedObjectGroup(choice) => self.pending_object_group = Some(choice),
            MagicOutcome::SuspendedProliferate(choice) => self.pending_proliferate = Some(choice),
            MagicOutcome::SuspendedComponent(choice) => self.pending_component = Some(choice),
            MagicOutcome::SuspendedDiscardPlacement(choice) => {
                self.pending_discard_placement = Some(choice);
            }
            outcome => return outcome_status(&outcome),
        }
        Ok(ActionStatus::Suspended)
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
