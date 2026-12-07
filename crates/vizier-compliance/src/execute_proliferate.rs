use vizier_core::PlayerId;
use vizier_magic::{MagicEngine, MagicOutcome};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, Driver, outcome_status};
use crate::ComplianceError;

impl Driver {
    pub(super) fn choose_proliferate(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self
            .pending_proliferate
            .take()
            .ok_or_else(|| ComplianceError::invalid("no pending proliferate decision"))?;
        if pending.authority != actor || action.occurrence != 0 {
            self.pending_proliferate = Some(pending);
            return Ok(ActionStatus::Rejected(
                "proliferate authority or occurrence is invalid".into(),
            ));
        }
        let Some(proto::value::Kind::List(list)) =
            action.value.as_ref().and_then(|value| value.kind.as_ref())
        else {
            return Err(ComplianceError::invalid(
                "proliferate choice requires a list",
            ));
        };
        if list.ordered {
            return Err(ComplianceError::invalid("proliferate choice is unordered"));
        }
        let mut objects = Vec::new();
        let mut players = Vec::new();
        for value in &list.values {
            match value.kind.as_ref() {
                Some(proto::value::Kind::Object(alias)) => {
                    objects.push(self.object(engine, alias)?);
                }
                Some(proto::value::Kind::Player(name)) => players.push(
                    *self
                        .players
                        .get(name)
                        .ok_or_else(|| ComplianceError::invalid("unknown proliferate player"))?,
                ),
                _ => {
                    return Err(ComplianceError::invalid(
                        "proliferate list requires permanent aliases or players",
                    ));
                }
            }
        }
        let command = pending
            .choose(objects, players)
            .ok_or_else(|| ComplianceError::invalid("proliferate answer is outside the choice"))?;
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("proliferate lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        // Proliferation can commit a counter change that opens another typed
        // decision, such as a Saga chapter's targets. Retain that continuation
        // through the same owner used by other committed commands.
        if matches!(outcome, MagicOutcome::Committed(_))
            && self.suspend_for_committed_choice(engine, next)?
        {
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedProliferate(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "proliferate repeated with no following choice action",
                ));
            }
            self.pending_proliferate = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        outcome_status(&outcome)
    }
}
