use super::{
    ActionStatus, ComplianceError, Driver, MagicEngine, MagicOutcome, PlayerId, outcome_status,
    proto,
};

impl Driver {
    pub(super) fn choose_tap_state(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self
            .pending_tap_state
            .take()
            .ok_or_else(|| ComplianceError::invalid("tap-state choice has no pending decision"))?;
        if pending.authority != actor {
            self.pending_tap_state = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        let declared_source = self.object(engine, &action.source)?;
        if action.occurrence != 0
            || !super::object_choice::choice_source_matches(engine, pending.source, declared_source)
        {
            self.pending_tap_state = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice source does not match the resolving spell".to_owned(),
            ));
        }
        // "You may tap or untap" also permits doing neither. The engine refuses
        // that answer for a mandatory untap-step choice on its own.
        let command = match action.value.as_ref().and_then(|value| value.kind.as_ref()) {
            Some(proto::value::Kind::RuleKey(value)) if value == "tap" => pending.choose(true),
            Some(proto::value::Kind::RuleKey(value)) if value == "untap" => pending.choose(false),
            Some(proto::value::Kind::RuleKey(value)) if value == "decline" => pending.cancel(),
            _ => {
                self.pending_tap_state = Some(pending);
                return Err(ComplianceError::invalid(
                    "tap-state choice requires tap, untap, or decline",
                ));
            }
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("tap-state choice lost its command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        if let MagicOutcome::SuspendedTapState(choice) = outcome {
            self.pending_tap_state = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        outcome_status(&outcome)
    }
}
