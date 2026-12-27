use vizier_core::{ObjectId, PlayerId};
use vizier_magic::MagicEngine;
use vizier_magic::state::ObjectReference;
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, Driver, acts_for, answered, object_choice::choice_source_matches};
use crate::ComplianceError;

impl Driver {
    pub(super) fn cancel_object_group(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        next: Option<&proto::action::Kind>,
        pending: &vizier_magic::PendingObjectGroupDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        if !acts_for(engine, pending.authority, actor) {
            return Ok(ActionStatus::Rejected(
                "cancel actor is not the decision authority".to_owned(),
            ));
        }
        if pending.kind != vizier_magic::ObjectGroupChoiceKind::CostPayment
            && !engine.pending_object_group_can_cancel()
        {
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
        answered(engine, &outcome, next)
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
        pending: &vizier_magic::PendingObjectGroupDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        if !acts_for(engine, pending.authority, actor) || action.occurrence != 0 {
            return Ok(ActionStatus::Rejected(
                "object-group choice authority or occurrence is invalid".to_owned(),
            ));
        }
        if let Some(source) = pending.source
            && !self.group_source_matches(engine, source, &action.source)?
        {
            return Ok(ActionStatus::Rejected(
                "choice source does not own the object-group decision".to_owned(),
            ));
        }
        let scalar = matches!(
            action.value.as_ref().and_then(|value| value.kind.as_ref()),
            Some(proto::value::Kind::Object(_) | proto::value::Kind::Integer(_))
        );
        let allow_scalar = pending.kind == vizier_magic::ObjectGroupChoiceKind::LibrarySelection
            && (pending.maximum == 1
                || (pending.ordered
                    && pending.minimum == 2
                    && pending.maximum == 2
                    && pending.candidates.len() == 2));
        let (mut objects, ordered) =
            self.choice_objects(engine, action, &pending.candidates, allow_scalar)?;
        if !scalar && pending.ordered != ordered && objects.len() > 1 {
            return Ok(ActionStatus::Rejected(
                "object-group ordering does not match the request".to_owned(),
            ));
        }
        // A scalar in a two-card complete ordering names the first card. The
        // other is forced, as in the sequential scry decision (rule 701.22a).
        if scalar
            && pending.minimum == 2
            && pending.maximum == 2
            && let Some(other) = pending
                .candidates
                .iter()
                .copied()
                .find(|candidate| !objects.contains(candidate))
        {
            objects.push(other);
        }
        // An order that leaves out some of the offered cards (rule 401.4).
        let short_order = pending.ordered
            && pending.kind == vizier_magic::ObjectGroupChoiceKind::LibrarySelection
            && usize::try_from(pending.minimum).is_ok_and(|minimum| objects.len() < minimum)
            && objects
                .iter()
                .all(|object| pending.candidates.contains(object));
        let command = match pending.choose(objects.clone()) {
            Some(command) => command,
            // A known but ineligible object is an illegal cost election, and a
            // short order is an illegal answer. Let the canonical decision
            // owner refuse it, including replay fences.
            None if pending.kind == vizier_magic::ObjectGroupChoiceKind::CostPayment
                || short_order =>
            {
                vizier_magic::MagicCommand::ChooseObjectGroup {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    objects,
                }
            }
            None => {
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
        answered(engine, &outcome, next)
    }

    pub(super) fn choose_discard_placement(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
        pending: &vizier_magic::PendingDiscardPlacementDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        let declared = self.object(engine, &action.source)?;
        if !acts_for(engine, pending.authority, actor)
            || action.occurrence != 0
            || pending.source != Some(declared)
        {
            return Ok(ActionStatus::Rejected(
                "discard-placement source, authority, or occurrence is invalid".to_owned(),
            ));
        }
        let (library_top, ordered) = self.choice_objects(engine, action, &pending.cards, false)?;
        if !ordered {
            return Ok(ActionStatus::Rejected(
                "discard placement requires an ordered object list".to_owned(),
            ));
        }
        // Submit known cards even when ineligible so each boundary checks
        // the ordered subset against its own pending decision.
        let command = vizier_magic::MagicCommand::ChooseDiscardPlacement {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            library_top,
        };
        let command_id = engine.pending_command_id().ok_or_else(|| {
            ComplianceError::fault("discard placement lost its suspended command")
        })?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        answered(engine, &outcome, next)
    }

    fn choice_objects(
        &self,
        engine: &MagicEngine,
        action: &proto::GeneralChoiceAction,
        candidates: &[ObjectId],
        allow_scalar: bool,
    ) -> Result<(Vec<ObjectId>, bool), ComplianceError> {
        let kind = action
            .value
            .as_ref()
            .and_then(|value| value.kind.as_ref())
            .ok_or_else(|| ComplianceError::invalid("choice requires an object-list value"))?;
        let object = |kind: &proto::value::Kind| match kind {
            proto::value::Kind::Object(alias) => self.object(engine, alias),
            proto::value::Kind::Integer(ordinal) => usize::try_from(*ordinal)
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
        };
        match kind {
            proto::value::Kind::List(list) => {
                let objects = list
                    .values
                    .iter()
                    .map(|value| {
                        value
                            .kind
                            .as_ref()
                            .ok_or_else(|| {
                                ComplianceError::invalid(
                                    "choice list requires object aliases or positive ordinals",
                                )
                            })
                            .and_then(&object)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok((objects, list.ordered))
            }
            proto::value::Kind::Object(_) | proto::value::Kind::Integer(_) if allow_scalar => {
                Ok((vec![object(kind)?], false))
            }
            _ => Err(ComplianceError::invalid(
                "choice requires an object-list value",
            )),
        }
    }
}

pub(in crate::execute) mod venture {
    //! Script the same indexed offer the public client answers; never invent a room.
    use crate::ComplianceError;
    use crate::execute::{ActionStatus, Driver, acts_for, answered};
    use vizier_core::PlayerId;
    use vizier_magic::MagicEngine;
    use vizier_protocol::vizier::test::compliance::v1 as proto;
    impl Driver {
        pub(in crate::execute) fn choose_venture(
            &mut self,
            engine: &mut MagicEngine,
            actor: PlayerId,
            action: &proto::GeneralChoiceAction,
            next: Option<&proto::action::Kind>,
            pending: &vizier_magic::PendingVentureDecision,
        ) -> Result<ActionStatus, ComplianceError> {
            if !acts_for(engine, pending.authority, actor) || action.occurrence != 0 {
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
            answered(engine, &outcome, next)
        }
    }
}
