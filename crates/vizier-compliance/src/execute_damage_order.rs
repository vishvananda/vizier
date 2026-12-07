use vizier_core::PlayerId;
use vizier_magic::{DamageInterceptionKind, MagicCommand, MagicEngine, MagicOutcome};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, Driver, outcome_status};
use crate::ComplianceError;

impl Driver {
    pub(super) fn choose_damage_order(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self.pending_damage_order.take().ok_or_else(|| {
            ComplianceError::invalid("general choice action has no pending damage replacement")
        })?;
        if pending.authority != actor {
            self.pending_damage_order = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        if action.occurrence != 0 {
            self.pending_damage_order = Some(pending);
            return Err(ComplianceError::invalid(
                "damage replacement choice currently requires occurrence zero",
            ));
        }
        let declared_source = self.object(engine, &action.source)?;
        let (expected_kind, selected_option) =
            match action.value.as_ref().and_then(|value| value.kind.as_ref()) {
                Some(proto::value::Kind::Boolean(true)) => {
                    (DamageInterceptionKind::Redirection, None)
                }
                Some(proto::value::Kind::Boolean(false)) => (DamageInterceptionKind::Decline, None),
                Some(proto::value::Kind::Integer(ordinal)) => {
                    let option = usize::try_from(*ordinal)
                        .ok()
                        .and_then(|index| index.checked_sub(1))
                        .and_then(|index| pending.options.get(index))
                        .ok_or_else(|| {
                            ComplianceError::invalid(
                                "damage replacement option ordinal is out of range",
                            )
                        })?;
                    (option.kind, Some(option.id))
                }
                _ => {
                    return Err(ComplianceError::invalid(
                        "damage replacement choice requires a boolean or one-based option ordinal",
                    ));
                }
            };
        let matches_option = |option: &&vizier_magic::PendingDamageInterceptionOption| {
            option.kind == expected_kind
                && selected_option.is_none_or(|selected| option.id == selected)
        };
        let matching = pending
            .options
            .iter()
            .filter(|option| option.source == Some(declared_source))
            .filter(matches_option)
            .map(|option| option.id)
            .collect::<Vec<_>>();
        let matching = if matching.is_empty() {
            pending
                .options
                .iter()
                .filter(|option| option.source.is_none())
                .filter(matches_option)
                .map(|option| option.id)
                .collect()
        } else {
            matching
        };
        let [option] = matching.as_slice() else {
            self.pending_damage_order = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice source does not have the requested damage replacement".to_owned(),
            ));
        };
        let command_id = engine.pending_command_id().ok_or_else(|| {
            ComplianceError::fault("damage replacement lost its suspended command")
        })?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            MagicCommand::ChooseDamageInterception {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                option: *option,
            },
        )?;
        if matches!(
            outcome,
            MagicOutcome::SuspendedDamageOrder(_)
                | MagicOutcome::SuspendedReplacement(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedObjectGroup(_)
                | MagicOutcome::SuspendedDiscardPlacement(_)
        ) {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "damage replacement choice suspended for another decision with no following choice action",
                ));
            }
            return self.primitive_outcome(outcome);
        }
        outcome_status(&outcome)
    }
}
