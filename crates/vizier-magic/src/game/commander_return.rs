//! CR 903.9a. Collect owner decisions before the simultaneous state-based moves.
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::query_environment::RulesEnvironment;
use super::{MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectGroupChoiceKind};
use crate::state::{
    MagicEventKind, MagicState, ObjectRole, RegionPlacement, RulesSource, TypedValue,
    ZoneChangeRequest, ZoneKind,
    commander::{COMMANDER_RETURN_RULE, is_commander, return_answer},
};
use vizier_core::{ObjectId, PlayerId};

fn opportunities(state: &MagicState, answered: bool) -> impl Iterator<Item = ObjectId> + '_ {
    state
        .objects_with_designations_in(state.active_game_id())
        .into_iter()
        .filter(move |&id| {
            state.objects().get(id).is_some_and(|object| {
                matches!(object.role, ObjectRole::ZoneCard)
                    && state
                        .active_instance()
                        .regions
                        .get(object.location.region)
                        .is_some_and(|region| {
                            matches!(region.kind, ZoneKind::Graveyard | ZoneKind::Exile)
                        })
                    && is_commander(state, object)
                    && object
                        .designations
                        .iter()
                        .any(|row| return_answer(row) == Some(answered))
            })
        })
}

pub(super) fn choice(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    state
        .active_flow_context()
        .ok()?
        .location(ZoneKind::Command, None)?;
    let query = queries.query(state);
    let mut remaining = std::collections::BTreeMap::<_, Vec<_>>::new();
    for object in opportunities(state, false) {
        if let Some(owner) = query.owner(object) {
            remaining.entry(owner).or_default().push(object);
        }
    }
    query.players_in_apnap_order_iter().find_map(|player| {
        let candidates = remaining.remove(&player)?;
        let maximum = u32::try_from(candidates.len()).ok()?;
        Some((
            player,
            ObjectGroupChoiceSpec {
                source: None,
                kind: ObjectGroupChoiceKind::CommanderReturn,
                minimum: 0,
                maximum,
                ordered: false,
                candidates,
            },
        ))
    })
}

pub(super) fn append_moves(state: &MagicState, requests: &mut Vec<ZoneChangeRequest>) {
    let Ok(context) = state.active_flow_context() else {
        return;
    };
    let Some(command) = context.location(ZoneKind::Command, None) else {
        return;
    };
    requests.extend(opportunities(state, true).map(|object| {
        ZoneChangeRequest::move_to(
            object,
            state.active_game_id(),
            command,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
    }));
}

pub(super) fn stage(spec: ObjectGroupChoiceSpec) -> InFlightStage {
    InFlightStage::ObjectGroupChoice {
        source: spec.source,
        kind: spec.kind,
        minimum: spec.minimum,
        maximum: spec.maximum,
        ordered: spec.ordered,
        candidates: spec.candidates,
    }
}

pub(super) fn pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject == InFlightSubject::TurnBoundary
            && matches!(
                cursor.stage,
                InFlightStage::ObjectGroupChoice {
                    kind: ObjectGroupChoiceKind::CommanderReturn,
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

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    use super::{
        CommandRejection, EngineFault,
        command::{faulted, rejected},
    };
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
    let Some((player, choice)) = choice(&engine.state, engine.query_environment()) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let mut cursor = engine.in_flight.clone().expect("pending commander return");
    if player != cursor.decision_player
        || player != meta.player
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || !cursor.matches_resume_meta(meta)
        || cursor.validate_fence_in(engine).is_err()
        || cursor.select_object_group(objects.clone()).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let events = choice
        .candidates
        .into_iter()
        .map(|id| {
            let object = engine
                .state
                .active_object(id)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            let accepted = objects.contains(&id);
            let after = object
                .designations
                .iter()
                .filter_map(|row| {
                    let mut row = row.clone();
                    if return_answer(&row) == Some(false) {
                        if !accepted {
                            return None;
                        }
                        row.value = TypedValue::Bool(true);
                    }
                    Some(row)
                })
                .collect();
            Ok(MagicEventKind::ObjectDesignationsChanged {
                object: id,
                before: object.designations.clone(),
                after,
            })
        })
        .collect::<Result<Vec<_>, EngineFault>>();
    let events = match events {
        Ok(events) => events,
        Err(error) => return faulted(error),
    };
    let pending = engine.in_flight.take();
    let outcome = engine.commit(original, RulesSource::Rule(COMMANDER_RETURN_RULE), events);
    if !outcome.accepted_boundary() {
        engine.in_flight = pending;
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}
