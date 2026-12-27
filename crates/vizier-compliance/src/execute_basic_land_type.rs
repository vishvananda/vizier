use vizier_content_magic::BasicLandType;

use super::{
    ActionStatus, ComplianceError, Driver, MagicEngine, PlayerId, acts_for, answered, proto,
};

impl Driver {
    pub(super) fn choose_basic_land_type(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
        pending: &vizier_magic::PendingBasicLandTypeDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        if !acts_for(engine, pending.authority, actor) {
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        let source = self.object(engine, &action.source)?;
        // A land that is played asks before it is a permanent: the source is
        // the card that is played.
        if !super::object_choice::choice_source_matches(engine, pending.source, source) {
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
        answered(engine, &outcome, next)
    }
}
