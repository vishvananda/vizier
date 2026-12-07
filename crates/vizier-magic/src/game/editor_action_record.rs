//! A played action is one typed edit, verified by replay at its exact prefix.
use super::{EditorActionStatus, MAX_ACTION_COMMANDS, PositionAction};
use crate::game::editor::{PositionDraft, PositionEditError, SemanticSetup, rebase};
use crate::{MagicCommand, MagicCommandMeta};
use vizier_core::Hash256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorRecordedAction {
    pub source_hash: Hash256,
    pub result_hash: Hash256,
    pub commands: Vec<(MagicCommandMeta, MagicCommand)>,
}

impl PositionAction {
    /// Capture one completed action for an atomic draft history step.
    /// This records native commands; it never records recipient view handles.
    ///
    /// # Errors
    /// Refuses pending, cancelled and unstarted sessions.
    pub fn record(&self) -> Result<EditorRecordedAction, PositionEditError> {
        if self.status != EditorActionStatus::Complete {
            return Err(PositionEditError::UnsafeBoundary);
        }
        Ok(EditorRecordedAction {
            source_hash: self.source.state.canonical_hash(),
            result_hash: self.engine.state.canonical_hash(),
            commands: self.commands.clone(),
        })
    }
}

pub(in crate::game::editor) fn apply(
    setup: &mut SemanticSetup,
    record: &EditorRecordedAction,
) -> Result<(), PositionEditError> {
    if record.commands.is_empty() || record.commands.len() > MAX_ACTION_COMMANDS {
        return Err(PositionEditError::Bounds);
    }
    if setup.engine().state.canonical_hash() != record.source_hash {
        return Err(PositionEditError::StaleRevision);
    }
    let mut engine = setup.engine().clone();
    rebase(&mut engine);
    let mut draft = PositionDraft {
        source_match: engine.match_id(),
        revision: 0,
        engine,
    };
    let mut action = draft.begin_action(0)?;
    for (meta, command) in &record.commands {
        let outcome = action.submit(*meta, command.clone())?;
        if outcome.refused() {
            return Err(PositionEditError::InvalidActionRecord);
        }
    }
    if action.status != EditorActionStatus::Complete
        || action.engine.state.canonical_hash() != record.result_hash
    {
        return Err(PositionEditError::InvalidActionRecord);
    }
    draft.accept_action(action)?;
    setup
        .continue_after_gameplay(draft.engine)
        .map_err(|_| PositionEditError::InvalidPosition)
}
