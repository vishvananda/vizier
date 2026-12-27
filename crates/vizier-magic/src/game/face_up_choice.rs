//! "As this Aura is turned face up, you may attach it to a creature" (rules
//! 614.1e and 708.11). The turn face up records that the permanent owes the
//! choice, and the choice is asked before the state-based actions are checked,
//! so nothing happens between.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::state::{
    DesignationOccurrenceId, DesignationState, Duration, FACE_UP_CHOICE_DESIGNATION,
    MagicEventKind, MagicState, ObjectReference, ObjectRole, RulesSource, TargetRef, TypedValue,
};
use vizier_content_magic::PermanentType;
use vizier_core::{ObjectId, PlayerId};

pub(crate) const RULE: crate::state::RuleTag = crate::state::RuleTag(708);

pub(super) fn is_record(value: &DesignationState) -> bool {
    value.kind == FACE_UP_CHOICE_DESIGNATION
        && value.value == TypedValue::Bool(true)
        && value.slot == 0
        && value.duration == Duration::Permanent
        && value.source == RulesSource::Rule(RULE)
}

/// The record of a permanent that owes its choice.
pub(super) fn owed(state: &MagicState, object: ObjectId) -> Result<MagicEventKind, EngineFault> {
    let value = state
        .objects()
        .get(object)
        .ok_or(EngineFault::StackObject)?;
    let id = value
        .designations
        .iter()
        .map(|record| record.id.0)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or(EngineFault::EffectIdentity)?
        .max(state.next_transaction.0);
    let mut after = value.designations.clone();
    after.push(DesignationState {
        id: DesignationOccurrenceId(id),
        kind: FACE_UP_CHOICE_DESIGNATION,
        slot: 0,
        value: TypedValue::Bool(true),
        source: RulesSource::Rule(RULE),
        created_at: state.next_timestamp,
        duration: Duration::Permanent,
    });
    Ok(MagicEventKind::ObjectDesignationsChanged {
        object,
        before: value.designations.clone(),
        after,
    })
}

struct Owed {
    permanent: ObjectId,
    chooser: PlayerId,
    hosts: Vec<ObjectId>,
}

fn hosts(query: RulesQuery<'_>, aura: ObjectId) -> Vec<ObjectId> {
    let mut hosts: Vec<_> = query
        .objects_in(query.location(crate::state::ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|&host| {
            query
                .object_has_permanent_type(host, PermanentType::Creature)
                .unwrap_or(false)
                && query.can_attach_aura(aura, host)
        })
        .collect();
    hosts.sort_unstable();
    hosts
}

/// The first permanent in APNAP order that owes its choice and has a host to
/// choose. One without a legal host asks nothing.
///
/// Work: the permanents with designations, and one pass of the battlefield for
/// each that owes a choice.
fn first(state: &MagicState, query: RulesQuery<'_>) -> Option<Owed> {
    let mut owing: Vec<(ObjectId, PlayerId)> = state
        .objects_with_designations_in(state.active_game_id())
        .into_iter()
        .filter_map(|id| {
            let object = state.objects().get(id)?;
            let ObjectRole::Permanent(permanent) = &object.role else {
                return None;
            };
            (!permanent.phased_out
                && object
                    .designations
                    .iter()
                    .any(|record| record.kind == FACE_UP_CHOICE_DESIGNATION))
            .then_some((id, query.current_controller(id).ok()??))
        })
        .collect();
    if owing.is_empty() {
        return None;
    }
    let order: Vec<_> = query.players_in_apnap_order_iter().collect();
    owing.sort_unstable_by_key(|&(id, player)| {
        (order.iter().position(|&value| value == player), id)
    });
    owing.into_iter().find_map(|(permanent, controller)| {
        let hosts = hosts(query, permanent);
        (!hosts.is_empty()).then_some(Owed {
            permanent,
            chooser: query.surviving_rule_chooser(controller)?,
            hosts,
        })
    })
}

fn spec(owed: &Owed) -> ObjectGroupChoiceSpec {
    ObjectGroupChoiceSpec {
        source: None,
        kind: ObjectGroupChoiceKind::FaceUpHost,
        minimum: 0,
        maximum: 1,
        ordered: false,
        candidates: owed.hosts.clone(),
    }
}

pub(super) fn choice(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let owed = first(state, queries.query(state))?;
    Some((owed.chooser, spec(&owed)))
}

pub(super) fn pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject == InFlightSubject::TurnBoundary
            && matches!(
                cursor.stage,
                InFlightStage::ObjectGroupChoice {
                    kind: ObjectGroupChoiceKind::FaceUpHost,
                    ..
                }
            )
    })
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    offered: &ObjectGroupChoiceSpec,
) -> bool {
    choice(&engine.state, engine.query_environment()).is_some_and(|(player, choice)| {
        player == cursor.decision_player && choice.same_selection_domain(offered)
    })
}

/// The events of the answer: the attachment, where a host was chosen, and the
/// end of the record.
fn answered(
    engine: &MagicEngine,
    permanent: ObjectId,
    host: Option<ObjectId>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let object = engine
        .state
        .objects()
        .get(permanent)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let mut events = vec![MagicEventKind::ObjectDesignationsChanged {
        object: permanent,
        before: object.designations.clone(),
        after: object
            .designations
            .iter()
            .filter(|record| record.kind != FACE_UP_CHOICE_DESIGNATION)
            .cloned()
            .collect(),
    }];
    if let Some(host) = host {
        events.extend(super::attach_object::source_events(
            engine,
            &ObjectReference::Live(permanent),
            &TargetRef::Object(host),
        )?);
    }
    Ok(events)
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    use super::command::{faulted, rejected};
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        ref objects,
    } = command
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let (key, original) = match engine.stored_resume(meta, &command) {
        Ok((key, stored)) => (key, stored.meta),
        Err(outcome) => return *outcome,
    };
    if let Err(rejection) = engine.validate_meta(meta) {
        return rejected(rejection);
    }
    let Some(owed) = first(&engine.state, engine.rules_query()) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let mut cursor = engine.in_flight.clone().expect("pending face-up choice");
    if owed.chooser != cursor.decision_player
        || owed.chooser != meta.player
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || !cursor.matches_resume_meta(meta)
        || cursor.validate_fence_in(engine).is_err()
        || cursor.select_object_group(objects.clone()).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let events = match answered(engine, owed.permanent, objects.first().copied()) {
        Ok(events) => events,
        Err(error) => return faulted(error),
    };
    let pending = engine.in_flight.take();
    let outcome = engine.commit(original, RulesSource::Rule(RULE), events);
    if !outcome.accepted_boundary() {
        engine.in_flight = pending;
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}
