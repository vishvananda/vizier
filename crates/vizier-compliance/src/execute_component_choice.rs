use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, ComplianceError, Driver, MagicEngine, outcome_status};

impl Driver {
    pub(super) fn choose_component(
        &mut self,
        engine: &mut MagicEngine,
        actor: vizier_core::PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let decision = self
            .pending_component
            .take()
            .ok_or_else(|| ComplianceError::fault("component choice disappeared"))?;
        if decision.authority != actor {
            self.pending_component = Some(decision);
            return Ok(ActionStatus::Rejected(
                "component choice actor is not the decision authority".to_owned(),
            ));
        }
        let Some(proto::value::Kind::Component(name)) =
            action.value.as_ref().and_then(|value| value.kind.as_ref())
        else {
            self.pending_component = Some(decision);
            return Ok(ActionStatus::Rejected(
                "component choice requires component \"Card Name\"".to_owned(),
            ));
        };
        let matches = decision
            .candidates
            .iter()
            .copied()
            .filter(|component| {
                engine
                    .component_definition(*component)
                    .and_then(|definition| engine.card_pack().name_for_definition(definition))
                    .is_some_and(|candidate| candidate == name)
            })
            .collect::<Vec<_>>();
        let [component] = matches.as_slice() else {
            self.pending_component = Some(decision);
            return Ok(ActionStatus::Rejected(
                "component choice must identify one candidate by card name".to_owned(),
            ));
        };
        let command = decision
            .choose(*component)
            .ok_or_else(|| ComplianceError::fault("matched component was not selectable"))?;
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("component choice lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, decision.player, command_id),
            command,
        )?;
        let status = outcome_status(&outcome)?;
        if matches!(status, ActionStatus::Committed) {
            self.settle_stack(engine)?;
            if self.pending_component.is_some() {
                if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                    return Err(ComplianceError::invalid(
                        "component choice suspended again with no following choice action",
                    ));
                }
                return Ok(ActionStatus::Suspended);
            }
        }
        Ok(status)
    }
}
