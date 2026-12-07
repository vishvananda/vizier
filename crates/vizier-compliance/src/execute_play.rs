//! A committed land play can open the same trigger-placement choices as a cast.
use super::{ActionStatus, ComplianceError, Driver, proto};
use vizier_core::PlayerId;
use vizier_magic::{MagicCommand, MagicEngine};

impl Driver {
    pub(super) fn play(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        play: &proto::PlayAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let (alias, back) = match play.object.strip_suffix("#back") {
            Some(alias) => (alias, true),
            None => (play.object.as_str(), false),
        };
        let object = self.object(engine, alias)?;
        let command = if back {
            MagicCommand::PlayBackFace { object }
        } else {
            MagicCommand::PlayLand { object }
        };
        let status = self.one(engine, actor, command)?;
        if matches!(status, ActionStatus::Committed)
            && self.suspend_for_committed_choice(engine, next)?
        {
            return Ok(ActionStatus::Suspended);
        }
        Ok(status)
    }
}
