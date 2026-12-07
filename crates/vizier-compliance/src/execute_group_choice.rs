use vizier_core::{ObjectId, PlayerId};
use vizier_magic::state::ObjectReference;
use vizier_magic::{MagicEngine, MagicOutcome};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, Driver, object_choice::choice_source_matches, outcome_status};
use crate::ComplianceError;

impl Driver {
    pub(super) fn cancel_object_group(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self
            .pending_object_group
            .take()
            .ok_or_else(|| ComplianceError::invalid("no pending object-group choice"))?;
        if pending.authority != actor {
            self.pending_object_group = Some(pending);
            return Ok(ActionStatus::Rejected(
                "cancel actor is not the decision authority".to_owned(),
            ));
        }
        if pending.kind != vizier_magic::ObjectGroupChoiceKind::CostPayment
            && !engine.pending_object_group_can_cancel()
        {
            self.pending_object_group = Some(pending);
            return Ok(ActionStatus::Rejected(
                "object-group choice is mandatory".to_owned(),
            ));
        }
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("object group lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            vizier_magic::MagicCommand::DecisionCancellation {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
            },
        )?;
        if matches!(outcome, MagicOutcome::Rejected(_)) {
            self.pending_object_group = Some(pending);
        }
        if matches!(outcome, MagicOutcome::Committed(_)) {
            return self.defer_pending_trigger_target(engine, next);
        }
        self.capture_extended_choice(outcome, next)
    }

    fn group_source_matches(
        &self,
        engine: &MagicEngine,
        source: ObjectId,
        alias: &str,
    ) -> Result<bool, ComplianceError> {
        let error = match self.object(engine, alias) {
            Ok(declared) => return Ok(choice_source_matches(engine, source, declared)),
            Err(error) => error,
        };
        let (Some(lineage), Ok(context)) = (
            self.lineages.get(alias),
            engine.state().active_flow_context(),
        ) else {
            return Err(error);
        };
        let Some(ObjectReference::LastKnown(snapshot)) = &context.flow().stack.resolving else {
            return Err(error);
        };
        Ok(engine
            .state()
            .serialization_record()
            .last_known
            .get(*snapshot)
            .is_some_and(|row| {
                row.object.id == source && row.object.provenance.lineage == *lineage
            }))
    }

    pub(super) fn choose_object_group(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self.pending_object_group.take().ok_or_else(|| {
            ComplianceError::invalid("general choice action has no pending object group")
        })?;
        if pending.authority != actor || action.occurrence != 0 {
            self.pending_object_group = Some(pending);
            return Ok(ActionStatus::Rejected(
                "object-group choice authority or occurrence is invalid".to_owned(),
            ));
        }
        if let Some(source) = pending.source
            && !self.group_source_matches(engine, source, &action.source)?
        {
            self.pending_object_group = Some(pending);
            return Ok(ActionStatus::Rejected(
                "choice source does not own the object-group decision".to_owned(),
            ));
        }
        let (objects, ordered) = self.choice_objects(engine, action, &pending.candidates)?;
        if pending.ordered != ordered {
            self.pending_object_group = Some(pending);
            return Ok(ActionStatus::Rejected(
                "object-group ordering does not match the request".to_owned(),
            ));
        }
        let command = match pending.choose(objects.clone()) {
            Some(command) => command,
            // A known but ineligible object is an illegal cost election. Let
            // the canonical decision owner refuse it, including replay fences.
            None if pending.kind == vizier_magic::ObjectGroupChoiceKind::CostPayment => {
                vizier_magic::MagicCommand::ChooseObjectGroup {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    objects,
                }
            }
            None => {
                if pending.kind != vizier_magic::ObjectGroupChoiceKind::CleanupDiscard {
                    return Err(ComplianceError::invalid(
                        "object-group answer is outside the pending choice",
                    ));
                }
                self.pending_object_group = Some(pending);
                return Ok(ActionStatus::Rejected(
                    "object-group answer is outside the pending choice".to_owned(),
                ));
            }
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("object group lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        if matches!(outcome, MagicOutcome::Rejected(_)) {
            self.pending_object_group = Some(pending);
        }
        if matches!(outcome, MagicOutcome::Committed(_)) {
            if let Some(choice) = engine.pending_object_choice_decision() {
                self.pending_object_choice = Some(choice);
                return Ok(ActionStatus::Suspended);
            }
            self.pending_object_group = engine.pending_object_group_decision();
            if self.pending_object_group.is_none() {
                return self.defer_pending_trigger_target(engine, next);
            }
        }
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            self.pending_payment = Some(payment);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::Suspended(decision) = outcome {
            return self.defer_trigger_target(decision, next);
        }
        if let MagicOutcome::SuspendedModes(decision) = outcome {
            self.pending_modes = Some(decision);
            return Ok(ActionStatus::Suspended);
        }
        self.capture_extended_choice(outcome, next)
    }

    pub(super) fn choose_discard_placement(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let pending = self.pending_discard_placement.take().ok_or_else(|| {
            ComplianceError::invalid("general choice action has no pending discard placement")
        })?;
        let declared = self.object(engine, &action.source)?;
        if pending.authority != actor || action.occurrence != 0 || pending.source != Some(declared)
        {
            self.pending_discard_placement = Some(pending);
            return Ok(ActionStatus::Rejected(
                "discard-placement source, authority, or occurrence is invalid".to_owned(),
            ));
        }
        let (library_top, ordered) = self.choice_objects(engine, action, &pending.cards)?;
        if !ordered {
            self.pending_discard_placement = Some(pending);
            return Ok(ActionStatus::Rejected(
                "discard placement requires an ordered object list".to_owned(),
            ));
        }
        let command = pending.choose(library_top).ok_or_else(|| {
            ComplianceError::invalid("discard-placement answer is outside the pending choice")
        })?;
        let command_id = engine.pending_command_id().ok_or_else(|| {
            ComplianceError::fault("discard placement lost its suspended command")
        })?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        self.capture_extended_choice(outcome, next)
    }

    fn choice_objects(
        &self,
        engine: &MagicEngine,
        action: &proto::GeneralChoiceAction,
        candidates: &[ObjectId],
    ) -> Result<(Vec<ObjectId>, bool), ComplianceError> {
        let kind = action
            .value
            .as_ref()
            .and_then(|value| value.kind.as_ref())
            .ok_or_else(|| ComplianceError::invalid("choice requires an object-list value"))?;
        let proto::value::Kind::List(list) = kind else {
            return Err(ComplianceError::invalid(
                "choice requires an object-list value",
            ));
        };
        let objects = list
            .values
            .iter()
            .map(|value| match value.kind.as_ref() {
                Some(proto::value::Kind::Object(alias)) => self.object(engine, alias),
                Some(proto::value::Kind::Integer(ordinal)) => usize::try_from(*ordinal)
                    .ok()
                    .and_then(|ordinal| ordinal.checked_sub(1))
                    .and_then(|index| candidates.get(index))
                    .copied()
                    .ok_or_else(|| {
                        ComplianceError::invalid("choice ordinal is outside the candidate list")
                    }),
                _ => Err(ComplianceError::invalid(
                    "choice list requires object aliases or positive ordinals",
                )),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok((objects, list.ordered))
    }

    pub(super) fn capture_extended_choice(
        &mut self,
        outcome: MagicOutcome,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let has_followup = matches!(
            next,
            Some(proto::action::Kind::Choose(_) | proto::action::Kind::Runner(_))
        );
        let can_cancel = matches!(next, Some(proto::action::Kind::CancelDecision(_)));
        let concedes = matches!(next, Some(proto::action::Kind::Concede(_)));
        match outcome {
            MagicOutcome::SuspendedObjectGroup(choice)
                if has_followup || can_cancel || concedes =>
            {
                self.pending_object_group = Some(choice);
                Ok(ActionStatus::Suspended)
            }
            MagicOutcome::SuspendedValueChoice(choice) if has_followup || concedes => {
                self.pending_value = Some(choice);
                Ok(ActionStatus::Suspended)
            }
            MagicOutcome::SuspendedVenture(choice) if has_followup => {
                self.pending_venture = Some(choice);
                Ok(ActionStatus::Suspended)
            }
            MagicOutcome::SuspendedProliferate(choice) if has_followup => {
                self.pending_proliferate = Some(choice);
                Ok(ActionStatus::Suspended)
            }
            MagicOutcome::SuspendedDiscardPlacement(choice) if has_followup || concedes => {
                self.pending_discard_placement = Some(choice);
                Ok(ActionStatus::Suspended)
            }
            MagicOutcome::SuspendedReplacement(choice) if has_followup => {
                self.pending_replacement = Some(choice);
                Ok(ActionStatus::Suspended)
            }
            MagicOutcome::SuspendedDamageOrder(choice) if has_followup => {
                self.pending_damage_order = Some(choice);
                Ok(ActionStatus::Suspended)
            }
            // A cleanup discard is answered inside the turn boundary, so the
            // next player's untap choices follow it in the same command.
            MagicOutcome::SuspendedTapState(choice) if has_followup => {
                self.pending_tap_state = Some(choice);
                Ok(ActionStatus::Suspended)
            }
            MagicOutcome::SuspendedObjectChoice(choice) if has_followup => {
                self.pending_object_choice = Some(choice);
                Ok(ActionStatus::Suspended)
            }
            MagicOutcome::SuspendedVariables(choice)
                if matches!(
                    next,
                    Some(proto::action::Kind::ChooseVariables(_) | proto::action::Kind::Choose(_))
                ) =>
            {
                self.pending_variables = Some(choice);
                Ok(ActionStatus::Suspended)
            }
            MagicOutcome::SuspendedObjectGroup(_)
            | MagicOutcome::SuspendedValueChoice(_)
            | MagicOutcome::SuspendedVenture(_)
            | MagicOutcome::SuspendedProliferate(_)
            | MagicOutcome::SuspendedDiscardPlacement(_)
            | MagicOutcome::SuspendedReplacement(_)
            | MagicOutcome::SuspendedDamageOrder(_)
            | MagicOutcome::SuspendedTapState(_)
            | MagicOutcome::SuspendedObjectChoice(_)
            | MagicOutcome::SuspendedVariables(_) => Err(ComplianceError::invalid(
                "choice suspended again with no following choice action",
            )),
            outcome => outcome_status(&outcome),
        }
    }
}

pub(in crate::execute) mod venture {
    //! Script the same indexed offer the public client answers; never invent a room.
    use crate::ComplianceError;
    use crate::execute::{ActionStatus, Driver};
    use vizier_core::PlayerId;
    use vizier_magic::{MagicEngine, MagicOutcome};
    use vizier_protocol::vizier::test::compliance::v1 as proto;
    impl Driver {
        pub(in crate::execute) fn suspend_for_committed_venture(
            &mut self,
            engine: &MagicEngine,
            next: Option<&proto::action::Kind>,
        ) -> Result<bool, ComplianceError> {
            let Some(choice) = engine.pending_venture_decision() else {
                return Ok(false);
            };
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "committed venture has no following choice action",
                ));
            }
            self.pending_venture = Some(choice);
            Ok(true)
        }
        pub(in crate::execute) fn choose_venture(
            &mut self,
            engine: &mut MagicEngine,
            actor: PlayerId,
            action: &proto::GeneralChoiceAction,
            next: Option<&proto::action::Kind>,
        ) -> Result<ActionStatus, ComplianceError> {
            let pending = self
                .pending_venture
                .take()
                .ok_or_else(|| ComplianceError::invalid("no pending venture decision"))?;
            if pending.authority != actor || action.occurrence != 0 {
                self.pending_venture = Some(pending);
                return Ok(ActionStatus::Rejected(
                    "venture authority or occurrence is invalid".into(),
                ));
            }
            let option = match action.value.as_ref().and_then(|value| value.kind.as_ref()) {
                Some(proto::value::Kind::Integer(index)) => usize::try_from(*index)
                    .ok()
                    .and_then(|index| pending.options.get(index))
                    .copied(),
                Some(proto::value::Kind::Definition(definition)) => {
                    let Some(proto::definition_ref::Kind::OracleName(name)) = &definition.kind
                    else {
                        return Err(ComplianceError::invalid(
                            "venture dungeon choice requires an Oracle name",
                        ));
                    };
                    pending.options.iter().copied().find(|option| match option {
                        vizier_magic::VentureOption::Dungeon(card) => {
                            engine.card_pack().name_for_definition(*card) == Some(name.as_str())
                        }
                        vizier_magic::VentureOption::Room(_) => false,
                    })
                }
                _ => None,
            }
            .ok_or_else(|| {
                ComplianceError::invalid("venture choice is outside the issued offer")
            })?;
            let command = pending
                .choose(option)
                .ok_or_else(|| ComplianceError::invalid("venture option is outside the offer"))?;
            let command_id = engine
                .pending_command_id()
                .ok_or_else(|| ComplianceError::fault("venture lost its suspended command"))?;
            let outcome = self.submit(
                engine,
                Self::decision_meta(engine, actor, pending.player, command_id),
                command,
            )?;
            if matches!(outcome, MagicOutcome::Rejected(_)) {
                self.pending_venture = Some(pending);
            }
            if matches!(outcome, MagicOutcome::Committed(_))
                && self.suspend_for_committed_choice(engine, next)?
            {
                return Ok(ActionStatus::Suspended);
            }
            self.capture_extended_choice(outcome, next)
        }
    }
}
