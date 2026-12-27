use vizier_core::PlayerId;
use vizier_magic::MagicEngine;
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, Driver, acts_for, answered};
use crate::ComplianceError;

impl Driver {
    pub(super) fn choose_proliferate(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
        pending: &vizier_magic::PendingProliferateDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        if !acts_for(engine, pending.authority, actor) || action.occurrence != 0 {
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
        answered(engine, &outcome, next)
    }
}
