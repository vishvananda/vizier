use vizier_core::PlayerId;
use vizier_magic::{MagicCommand, MagicEngine, MagicOutcome};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, Driver, outcome_status};
use crate::ComplianceError;

impl Driver {
    pub(super) fn choose_replacement(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self.pending_replacement.take().ok_or_else(|| {
            ComplianceError::invalid("general choice action has no pending replacement")
        })?;
        if pending.authority != actor {
            self.pending_replacement = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        if action.occurrence != 0 {
            self.pending_replacement = Some(pending);
            return Err(ComplianceError::invalid(
                "replacement choice currently requires occurrence zero",
            ));
        }
        let declared_source = self.object(engine, &action.source)?;
        let answer = action.value.as_ref().and_then(|value| value.kind.as_ref());
        let option = if pending
            .options
            .iter()
            .all(|option| option.kind.is_destruction_protection())
        {
            let Some(proto::value::Kind::Integer(ordinal)) = answer else {
                self.pending_replacement = Some(pending);
                return Err(ComplianceError::invalid(
                    "destruction replacement choice requires an option ordinal",
                ));
            };
            let found = u32::try_from(*ordinal)
                .ok()
                .and_then(|ordinal| pending.options.iter().find(|option| option.id == ordinal));
            let Some(selected) =
                found.filter(|option| option.source.is_none_or(|source| source == declared_source))
            else {
                self.pending_replacement = Some(pending);
                return Ok(ActionStatus::Rejected(
                    "destruction replacement choice does not match an offered source".to_owned(),
                ));
            };
            selected.id
        } else {
            let result = ordinary_option(&pending, declared_source, answer);
            let Ok(Some(option)) = result else {
                self.pending_replacement = Some(pending);
                result?;
                return Ok(ActionStatus::Rejected(
                    "choice source is not an offered replacement".to_owned(),
                ));
            };
            option
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("replacement lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            MagicCommand::ChooseReplacement {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                option,
            },
        )?;
        if matches!(
            outcome,
            MagicOutcome::SuspendedReplacement(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedTapState(_)
        ) {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "replacement choice suspended for another decision with no following choice action",
                ));
            }
            return self.primitive_outcome(outcome);
        }
        if matches!(outcome, MagicOutcome::Committed(_))
            && let Some(choice) = engine.pending_object_group_decision()
        {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "replacement choice committed an object group with no following choice action",
                ));
            }
            self.pending_object_group = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        outcome_status(&outcome)
    }
}

fn ordinary_option(
    pending: &vizier_magic::PendingReplacementDecision,
    declared_source: vizier_core::ObjectId,
    answer: Option<&proto::value::Kind>,
) -> Result<Option<u32>, ComplianceError> {
    let Some(proto::value::Kind::Boolean(selected)) = answer else {
        return Err(ComplianceError::invalid(
            "replacement choice requires a boolean value",
        ));
    };
    let mut matching = pending
        .options
        .iter()
        .filter(|option| option.source == Some(declared_source));
    let Some(option) = matching.next() else {
        return Ok(None);
    };
    if matching.next().is_some() {
        return Err(ComplianceError::invalid(
            "choice source has ambiguous replacement options",
        ));
    }
    Ok(Some(if *selected { option.id } else { 0 }))
}
