use vizier_core::PlayerId;
use vizier_magic::MagicEngine;
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ActionStatus, Driver, acts_for, answered};
use crate::ComplianceError;

/// The one candidate that says yes to an optional effect or to a payment
/// without a choice of objects. A script answers either with a truth value.
fn accepting_marker(
    engine: &MagicEngine,
    pending: &vizier_magic::PendingObjectChoiceDecision,
) -> Option<vizier_core::ObjectId> {
    let [marker] = pending.candidates.as_slice() else {
        return None;
    };
    (engine.offers_optional_resolution(pending.source)
        || engine.pending_resolution_payment_decision().is_some())
    .then_some(*marker)
}

impl Driver {
    pub(super) fn cancel_object_choice(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        next: Option<&proto::action::Kind>,
        pending: &vizier_magic::PendingObjectChoiceDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        if !acts_for(engine, pending.authority, actor) {
            return Ok(ActionStatus::Rejected(
                "cancel actor is not the decision authority".to_owned(),
            ));
        }
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("object choice lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            pending.cancel(),
        )?;
        answered(engine, &outcome, next)
    }

    pub(super) fn choose_object(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
        pending: &vizier_magic::PendingObjectChoiceDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        if !acts_for(engine, pending.authority, actor) {
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        if action.occurrence != 0 {
            return Err(ComplianceError::invalid(
                "object choice currently requires occurrence zero",
            ));
        }
        let declared_source = self.object(engine, &action.source)?;
        if !choice_source_matches(engine, pending.source, declared_source) {
            return Ok(ActionStatus::Rejected(
                "choice source does not match the pending instruction".to_owned(),
            ));
        }
        if matches!(
            action.value.as_ref().and_then(|value| value.kind.as_ref()),
            Some(proto::value::Kind::List(list)) if list.values.is_empty()
        ) {
            return self.cancel_object_choice(engine, actor, next, pending);
        }
        let value = action.value.as_ref().and_then(|value| value.kind.as_ref());
        let requested = match (value, accepting_marker(engine, pending)) {
            (Some(proto::value::Kind::Boolean(accept)), Some(marker)) => {
                if !accept {
                    return self.cancel_object_choice(engine, actor, next, pending);
                }
                marker
            }
            (Some(proto::value::Kind::Object(alias)), _) => self.object(engine, alias)?,
            (Some(proto::value::Kind::Integer(ordinal)), _) => usize::try_from(*ordinal)
                .ok()
                .and_then(|index| index.checked_sub(1))
                .and_then(|index| pending.candidates.get(index))
                .copied()
                .ok_or_else(|| ComplianceError::invalid("object choice ordinal is out of range"))?,
            _ => {
                return Err(ComplianceError::invalid(
                    "object choice requires an object or one-based candidate ordinal",
                ));
            }
        };
        let object = accepted_source_candidate(engine, pending, declared_source, requested)
            .or_else(|| departed_candidate(engine, pending, requested))
            .unwrap_or(requested);
        let Some(command) = pending.choose(object) else {
            return Ok(ActionStatus::Rejected(
                "chosen object is not eligible".to_owned(),
            ));
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("object choice lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        answered(engine, &outcome, next)
    }
}

fn accepted_source_candidate(
    engine: &MagicEngine,
    pending: &vizier_magic::PendingObjectChoiceDecision,
    declared_source: vizier_core::ObjectId,
    requested: vizier_core::ObjectId,
) -> Option<vizier_core::ObjectId> {
    // Optional instructions can offer their resolving stack object as a
    // finish/accept marker alongside ordinary candidates (for example surveil).
    // The portable source alias names the permanent for a stack ability.
    (pending.candidates.contains(&pending.source) && requested == declared_source)
        .then_some(())
        .filter(|()| choice_source_matches(engine, pending.source, requested))
        .map(|()| pending.source)
}

/// A source of damage that has left is offered as it last was (rule 609.7a).
/// The record names its card, which is a new object now.
fn departed_candidate(
    engine: &MagicEngine,
    pending: &vizier_magic::PendingObjectChoiceDecision,
    requested: vizier_core::ObjectId,
) -> Option<vizier_core::ObjectId> {
    if pending.candidates.contains(&requested) {
        return None;
    }
    pending
        .candidates
        .iter()
        .copied()
        .find(|candidate| engine.departed_choice_matches(*candidate, requested))
}

pub(super) fn choice_source_matches(
    engine: &MagicEngine,
    stack_object: vizier_core::ObjectId,
    declared_source: vizier_core::ObjectId,
) -> bool {
    stack_object == declared_source
        || engine.resolution_choice_source_matches(stack_object, declared_source)
}
