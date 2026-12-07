use vizier_content_magic::{BasicLandType, LandType};
use vizier_core::PlayerId;
use vizier_magic::{MagicEngine, MagicOutcome};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, ComplianceError, Driver};

impl Driver {
    pub(super) fn choose_card_name(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self
            .pending_value
            .take()
            .ok_or_else(|| ComplianceError::invalid("card-name choice has no pending decision"))?;
        if pending.authority != actor {
            self.pending_value = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        if action.occurrence != 0
            || !super::object_choice::choice_source_matches(
                engine,
                pending.source,
                self.object(engine, &action.source)?,
            )
        {
            self.pending_value = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice source does not match the resolving artifact".to_owned(),
            ));
        }
        let selected = match (
            pending.candidates.first(),
            action.value.as_ref().and_then(|value| value.kind.as_ref()),
        ) {
            (
                Some(vizier_magic::state::DecisionValue::VoteOption(_)),
                Some(proto::value::Kind::Integer(ordinal)),
            ) => u16::try_from(*ordinal)
                .ok()
                .and_then(|value| value.checked_sub(1))
                .map(vizier_magic::state::DecisionValue::VoteOption),
            (
                Some(vizier_magic::state::DecisionValue::BasicLandType(_)),
                Some(proto::value::Kind::RuleKey(name)),
            ) => BasicLandType::ALL
                .into_iter()
                .find(|land_type| land_type.oracle_name().eq_ignore_ascii_case(name))
                .map(vizier_magic::state::DecisionValue::BasicLandType),
            (
                Some(vizier_magic::state::DecisionValue::LandType(_)),
                Some(proto::value::Kind::RuleKey(name)),
            ) => LandType::ALL
                .into_iter()
                .find(|land_type| land_type.oracle_name().eq_ignore_ascii_case(name))
                .map(vizier_magic::state::DecisionValue::LandType),
            (
                Some(vizier_magic::state::DecisionValue::CounterKind(_)),
                Some(proto::value::Kind::RuleKey(name)),
            ) => crate::fixture::counter_kind(name)
                .ok()
                .map(vizier_magic::state::DecisionValue::CounterKind),
            (
                Some(vizier_magic::state::DecisionValue::CreatureType(_)),
                Some(proto::value::Kind::RuleKey(name)),
            ) => engine
                .card_pack()
                .catalog()
                .registries
                .subtypes
                .id_for(name)
                .map(vizier_magic::state::DecisionValue::CreatureType),
            (
                Some(vizier_magic::state::DecisionValue::CardName(_)),
                Some(proto::value::Kind::RuleKey(name)),
            ) => engine
                .card_pack()
                .catalog()
                .registries
                .card_names
                .id_for(name)
                .map(vizier_magic::state::DecisionValue::CardName),
            (
                Some(vizier_magic::state::DecisionValue::Color(_)),
                Some(proto::value::Kind::Integer(ordinal)),
            ) => usize::try_from(*ordinal)
                .ok()
                .and_then(|ordinal| ordinal.checked_sub(1))
                .and_then(|index| vizier_magic::state::Color::ALL.get(index).copied())
                .map(vizier_magic::state::DecisionValue::Color),
            (
                Some(vizier_magic::state::DecisionValue::Bool(_)),
                Some(proto::value::Kind::Boolean(value)),
            ) => Some(vizier_magic::state::DecisionValue::Bool(*value)),
            _ => None,
        };
        let Some(selected) = selected.filter(|value| pending.candidates.contains(value)) else {
            self.pending_value = Some(pending);
            return Ok(ActionStatus::Rejected(
                "chosen value is not eligible".to_owned(),
            ));
        };
        let command = vizier_magic::MagicCommand::ChooseValue {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            value: selected,
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("card-name choice lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        match outcome {
            MagicOutcome::Committed(_) => {
                if let Some(choice) = engine.pending_value_decision() {
                    self.pending_value = Some(choice);
                    Ok(ActionStatus::Suspended)
                } else if let Some(choice) = engine.pending_object_choice_decision() {
                    self.pending_object_choice = Some(choice);
                    Ok(ActionStatus::Suspended)
                } else {
                    Ok(ActionStatus::Committed)
                }
            }
            MagicOutcome::Rejected(reason) => {
                self.pending_value = Some(pending);
                Ok(ActionStatus::Rejected(format!("{reason}")))
            }
            MagicOutcome::Faulted(error) => {
                self.pending_value = Some(pending);
                Err(ComplianceError::fault(format!("engine fault: {error}")))
            }
            other => self.primitive_outcome(other),
        }
    }
}
