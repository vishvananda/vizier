//! Execute one real action in an isolated draft, stopping before another pass.
use super::{PositionDraft, PositionEditError, SemanticSetup, rebase};
use crate::game::MagicEngineRecord;
use crate::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, MagicSubmission,
};

#[path = "editor_action_record.rs"]
mod record;
pub use record::EditorRecordedAction;
pub(super) use record::apply as apply_record;
pub(super) const MAX_ACTION_COMMANDS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorActionStatus {
    Ready,
    Pending,
    Complete,
    Cancelled,
}

/// Private authoring session. Dropping it cancels without changing the draft.
/// The host must not attach bots or automatic priority policies to this engine.
pub struct PositionAction {
    source: MagicEngineRecord,
    revision: u64,
    engine: MagicEngine,
    status: EditorActionStatus,
    commands: Vec<(MagicCommandMeta, MagicCommand)>,
}

impl PositionDraft {
    /// Validate consequences and prepare one action without altering this draft.
    /// The caller must show the normalized candidate before requesting the action.
    ///
    /// # Errors
    /// Refuses stale revisions and positions without an editable priority boundary.
    pub fn begin_action(&self, revision: u64) -> Result<PositionAction, PositionEditError> {
        let engine = self.validate(revision)?;
        engine.begin_position_edit()?;
        Ok(PositionAction {
            source: self.engine.serialization_record(),
            revision,
            engine,
            status: EditorActionStatus::Ready,
            commands: Vec::new(),
        })
    }

    /// Adopt the completed action atomically as one draft revision. The caller
    /// retains the pre-action draft for undo and the transcript for persistence.
    ///
    /// # Errors
    /// Refuses stale/foreign sessions, pending or cancelled actions, and invalid state.
    pub fn accept_action(&mut self, action: PositionAction) -> Result<(), PositionEditError> {
        if action.revision != self.revision || action.source != self.engine.serialization_record() {
            return Err(PositionEditError::StaleRevision);
        }
        if action.status != EditorActionStatus::Complete
            || action.engine.in_flight.is_some()
            || action.engine.boundary_work.is_some()
        {
            return Err(PositionEditError::UnsafeBoundary);
        }
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(PositionEditError::Bounds)?;
        let mut candidate = action.engine;
        rebase(&mut candidate);
        let candidate = SemanticSetup::new(candidate)
            .and_then(SemanticSetup::finish_at_observed_boundary)
            .map_err(|_| PositionEditError::InvalidPosition)?;
        self.engine = candidate;
        self.revision = revision;
        Ok(())
    }
}

impl PositionAction {
    #[must_use]
    pub const fn status(&self) -> EditorActionStatus {
        self.status
    }

    /// Private state for the existing projection/choice machinery.
    #[must_use]
    pub fn engine(&self) -> &MagicEngine {
        &self.engine
    }

    #[must_use]
    pub fn commands(&self) -> &[(MagicCommandMeta, MagicCommand)] {
        &self.commands
    }

    /// Submit the initial card action or one of its ordinary engine decisions.
    /// Costs, trigger placement and pending choices use production rules. A
    /// completed command with further trigger choices is still pending.
    ///
    /// # Errors
    /// Refuses passes, unrelated actions, closed sessions and oversized transcripts.
    pub fn submit(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> Result<MagicOutcome, PositionEditError> {
        self.submit_tracked(meta, command)
            .map(|submission| submission.outcome)
    }

    /// Submit through normal rules and retain the original command's receipt.
    /// Yielded engine work completes through the ordinary synchronous driver.
    ///
    /// # Errors
    /// Refuses unrelated commands, closed sessions and oversized transcripts.
    pub fn submit_tracked(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> Result<MagicSubmission, PositionEditError> {
        if meta.origin != CommandOrigin::Player || !allowed(self.status, &command) {
            return Err(PositionEditError::UnsupportedAction);
        }
        if self.commands.len() >= MAX_ACTION_COMMANDS {
            return Err(PositionEditError::Bounds);
        }
        let mut candidate = self.engine.clone();
        let submission = candidate.submit_completed_tracked(meta, command.clone());
        if submission.outcome.refused() {
            return Ok(submission);
        }
        self.status = if matches!(submission.outcome, MagicOutcome::DecisionAborted) {
            EditorActionStatus::Cancelled
        } else if candidate.in_flight.is_some() || candidate.boundary_work.is_some() {
            EditorActionStatus::Pending
        } else {
            EditorActionStatus::Complete
        };
        self.commands.push((meta, command));
        self.engine = candidate;
        Ok(submission)
    }
}

fn allowed(status: EditorActionStatus, command: &MagicCommand) -> bool {
    match status {
        EditorActionStatus::Ready => matches!(
            command,
            MagicCommand::ActivateAbility { .. }
                | MagicCommand::ActivateManaAbility { .. }
                | MagicCommand::ActivateManaAbilityWithTriggeredMana { .. }
                | MagicCommand::CastSpell { .. }
                | MagicCommand::PlayLand { .. }
                | MagicCommand::PlayBackFace { .. }
        ),
        EditorActionStatus::Pending => matches!(
            command,
            MagicCommand::ChooseValue { .. }
                | MagicCommand::ChooseTriggerOrder { .. }
                | MagicCommand::ChooseModes { .. }
                | MagicCommand::ChooseVariables { .. }
                | MagicCommand::ChooseTargets { .. }
                | MagicCommand::ChooseObject { .. }
                | MagicCommand::ChooseTappedState { .. }
                | MagicCommand::ChooseBasicLandType { .. }
                | MagicCommand::ChooseTextWordSubstitution { .. }
                | MagicCommand::ChooseManaAbility { .. }
                | MagicCommand::ChooseDamageInterception { .. }
                | MagicCommand::ChooseReplacement { .. }
                | MagicCommand::ChooseObjectGroup { .. }
                | MagicCommand::ChooseProliferate { .. }
                | MagicCommand::ChooseComponent { .. }
                | MagicCommand::ChooseDiscardPlacement { .. }
                | MagicCommand::ChoosePayment { .. }
                | MagicCommand::DecisionCancellation { .. }
        ),
        EditorActionStatus::Complete | EditorActionStatus::Cancelled => false,
    }
}
