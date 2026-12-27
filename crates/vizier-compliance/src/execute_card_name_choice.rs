use vizier_content_magic::{BasicLandType, LandType};
use vizier_core::PlayerId;
use vizier_magic::MagicEngine;
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, ComplianceError, Driver, acts_for, taken_over};

impl Driver {
    pub(super) fn choose_card_name(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        pending: &vizier_magic::PendingValueDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        if !acts_for(engine, pending.authority, actor) {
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
            // An optional ballot that its player does not cast.
            (
                Some(
                    vizier_magic::state::DecisionValue::VoteOption(_)
                    | vizier_magic::state::DecisionValue::Color(_),
                ),
                Some(proto::value::Kind::Boolean(false)),
            ) => Some(vizier_magic::state::DecisionValue::Bool(false)),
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
                Some(vizier_magic::state::DecisionValue::CardType(_)),
                Some(proto::value::Kind::RuleKey(name)),
            ) => vizier_content_magic::DeckCardType::from_oracle_name(name)
                .map(vizier_magic::state::DecisionValue::CardType),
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
            // No candidate stands for every card name.
            (
                Some(vizier_magic::state::DecisionValue::CardName(_)) | None,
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
                Some(vizier_magic::state::DecisionValue::Player(_)),
                Some(proto::value::Kind::Player(name)),
            ) => self
                .players
                .get(name)
                .copied()
                .map(vizier_magic::state::DecisionValue::Player),
            (
                Some(vizier_magic::state::DecisionValue::Bool(_)),
                Some(proto::value::Kind::Boolean(value)),
            ) => Some(vizier_magic::state::DecisionValue::Bool(*value)),
            _ => None,
        };
        // The engine checks a name that no list holds.
        let Some(selected) = selected
            .filter(|value| pending.candidates.is_empty() || pending.candidates.contains(value))
        else {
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
        // A yes can ask further: another value, objects, or the targets of a
        // reflexive trigger (603.12).
        taken_over(engine, &outcome)
    }
}
