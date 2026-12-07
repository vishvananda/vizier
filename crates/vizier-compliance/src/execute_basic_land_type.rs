use vizier_content_magic::BasicLandType;

use super::{ActionStatus, ComplianceError, Driver, MagicEngine, PlayerId, proto};

impl Driver {
    pub(super) fn choose_basic_land_type(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self.pending_basic_land_type.take().ok_or_else(|| {
            ComplianceError::invalid("basic-land-type choice has no pending decision")
        })?;
        if pending.authority != actor {
            self.pending_basic_land_type = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        let source = self.object(engine, &action.source)?;
        if !engine.resolution_choice_source_matches(pending.source, source) {
            self.pending_basic_land_type = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice source does not match the resolving spell".to_owned(),
            ));
        }
        let land_type = match action.value.as_ref().and_then(|value| value.kind.as_ref()) {
            Some(proto::value::Kind::RuleKey(value)) if value == "plains" => BasicLandType::Plains,
            Some(proto::value::Kind::RuleKey(value)) if value == "island" => BasicLandType::Island,
            Some(proto::value::Kind::RuleKey(value)) if value == "swamp" => BasicLandType::Swamp,
            Some(proto::value::Kind::RuleKey(value)) if value == "mountain" => {
                BasicLandType::Mountain
            }
            Some(proto::value::Kind::RuleKey(value)) if value == "forest" => BasicLandType::Forest,
            _ => {
                self.pending_basic_land_type = Some(pending);
                return Err(ComplianceError::invalid(
                    "basic-land-type choice requires plains, island, swamp, mountain, or forest",
                ));
            }
        };
        let command_id = engine.pending_command_id().ok_or_else(|| {
            ComplianceError::fault("basic-land-type choice lost its suspended command")
        })?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            pending.choose(land_type),
        )?;
        match outcome {
            vizier_magic::MagicOutcome::Committed(_) => Ok(ActionStatus::Committed),
            vizier_magic::MagicOutcome::SuspendedBasicLandType(choice) => {
                if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                    self.pending_basic_land_type = Some(choice);
                    return Err(ComplianceError::invalid(
                        "basic-land-type choice suspended again with no following choice action",
                    ));
                }
                self.pending_basic_land_type = Some(choice);
                Ok(ActionStatus::Suspended)
            }
            vizier_magic::MagicOutcome::Rejected(reason) => {
                self.pending_basic_land_type = Some(pending);
                Ok(ActionStatus::Rejected(format!("{reason}")))
            }
            vizier_magic::MagicOutcome::Faulted(error) => {
                self.pending_basic_land_type = Some(pending);
                Err(ComplianceError::fault(format!("engine fault: {error}")))
            }
            vizier_magic::MagicOutcome::SuspendedModes(_)
            | vizier_magic::MagicOutcome::Suspended(_) => {
                if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                    return Err(ComplianceError::invalid(
                        "entry value suspended with no following answer",
                    ));
                }
                self.primitive_outcome(outcome)
            }
            _ => {
                self.pending_basic_land_type = Some(pending);
                Err(ComplianceError::invalid(
                    "basic-land-type answer did not complete the mandatory choice",
                ))
            }
        }
    }
}
