use vizier_core::PlayerId;
use vizier_magic::{MagicCommand, MagicEngine, MagicOutcome};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, ComplianceError, Driver, outcome_status};

impl Driver {
    pub(super) fn choose_trigger_order(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = engine
            .pending_trigger_order_decision()
            .ok_or_else(|| ComplianceError::invalid("ordering choice has no pending decision"))?;
        if pending.authority != actor || action.occurrence != 0 {
            return Ok(ActionStatus::Rejected(
                "trigger-order authority or occurrence is invalid".to_owned(),
            ));
        }
        // As with source-less object-group choices, the current controller decision
        // owns this answer. The fixture source does not narrow the controller's group.
        let Some(proto::value::Kind::List(list)) =
            action.value.as_ref().and_then(|value| value.kind.as_ref())
        else {
            return Err(ComplianceError::invalid(
                "trigger order requires an ordered integer list",
            ));
        };
        if !list.ordered {
            return Err(ComplianceError::invalid(
                "trigger order requires an ordered integer list",
            ));
        }
        let order = list
            .values
            .iter()
            .map(|value| match value.kind {
                Some(proto::value::Kind::Integer(value)) => u32::try_from(value).map_err(|_| {
                    ComplianceError::invalid("trigger option is outside the ordinal range")
                }),
                _ => Err(ComplianceError::invalid(
                    "trigger order contains a non-integer option",
                )),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let command = MagicCommand::ChooseTriggerOrder {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            order,
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("trigger order lost its parent command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        if let MagicOutcome::Suspended(decision) = outcome {
            return self.defer_trigger_target(decision, next);
        }
        if matches!(outcome, MagicOutcome::Committed(_)) {
            if engine.pending_trigger_order_decision().is_some() {
                return Ok(ActionStatus::Suspended);
            }
            if let Some(choice) = engine.pending_target_decision() {
                if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                    return Err(ComplianceError::invalid(
                        "ordered trigger needs a following target choice",
                    ));
                }
                self.pending_target_choice = Some(choice);
                return Ok(ActionStatus::Suspended);
            }
        }
        outcome_status(&outcome)
    }
}
