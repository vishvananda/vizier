//! Refresh a surviving player's typed request after departure cleanup.

use std::collections::{BTreeMap, BTreeSet};

use super::{Prefix, run, simultaneous_sacrifice, validate};
use crate::game::command::faulted;
use crate::game::in_flight::InFlightStage;
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, CoordinatedLandSelectionPhase, EvaluationRequest, LastKnownId, MagicEventKind,
};
use vizier_core::ObjectId;

pub(in crate::game) fn concede(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    let evaluation = cursor.evaluation.as_ref()?;
    if let Some(request) = super::public_library_piles::request(evaluation)
        && cursor.address == engine.state.active_flow_address()
    {
        if let Err(error) = validate(engine, cursor) {
            return Some(faulted(error));
        }
        if request.controller == meta.player {
            let interrupted = engine.in_flight.take();
            let outcome = engine.commit(
                meta,
                crate::state::RulesSource::Rule(crate::state::RuleTag(104)),
                departure.to_vec(),
            );
            if outcome.refused() {
                engine.in_flight = interrupted;
            }
            return Some(outcome);
        }
        let object = cursor.subject.object();
        let mut evaluation = evaluation.clone();
        if let Err(error) =
            super::public_library_piles::refresh_opponent(&mut evaluation, meta.player)
        {
            return Some(faulted(error));
        }
        let mut plan = super::resolution_prefix(engine, object);
        plan.before.extend_from_slice(departure);
        return Some(run(
            engine,
            meta,
            object,
            evaluation,
            Some(Prefix::RefreshRequest(plan)),
        ));
    }
    if super::simultaneous_sacrifice::pending(engine)
        && cursor.address == engine.state.active_flow_address()
    {
        let cursor = cursor.clone();
        return Some(concede_simultaneous_sacrifice(
            engine, meta, departure, cursor,
        ));
    }
    if (evaluation.requests.is_empty()
        && !matches!(cursor.stage, InFlightStage::DiscardPlacementChoice { .. }))
        || cursor.address != engine.state.active_flow_address()
        || (!matches!(cursor.stage, InFlightStage::DamageOrder { .. })
            && !matches!(
                evaluation.requests.front(),
                Some(EvaluationRequest::Vote(_) | EvaluationRequest::ResourcePayment(_))
            )
            && departure.iter().any(|event| {
                matches!(event, MagicEventKind::ParticipationChanged { player, .. }
                    if *player == cursor.decision_player)
            }))
    {
        // CR 800.4g requires a player-selection decision if this chooser left.
        // Do not answer for them or change the resolving effect's controller.
        return None;
    }
    if let Err(error) = validate(engine, cursor) {
        return Some(faulted(error));
    }
    let object = cursor.subject.object();
    let evaluation = evaluation.clone();
    let mut plan = super::resolution_prefix(engine, object);
    if let Some(EvaluationRequest::Vote(vote)) = evaluation.requests.front() {
        plan.before.extend_from_slice(departure);
        let cause = CauseRef::Command(meta.command_id);
        let refreshed = engine
            .query_staged_state_with_cursor(engine.state.clone(), None, |view| {
                super::stage(view, object, cause, plan.clone())
            })
            .and_then(|(state, _, _)| {
                engine.query_staged_state(state, |view| {
                    super::voting::refresh_after_departure(view, object, vote)
                })
            });
        return Some(match refreshed {
            Ok(evaluation) => run(
                engine,
                meta,
                object,
                evaluation,
                Some(Prefix::RefreshRequest(plan)),
            ),
            Err(error) => faulted(error),
        });
    }
    if let Some(EvaluationRequest::CounterDistribution(request)) = evaluation.requests.front() {
        plan.before.extend_from_slice(departure);
        let cause = CauseRef::Command(meta.command_id);
        let refreshed = engine
            .query_staged_state_with_cursor(engine.state.clone(), None, |view| {
                super::stage(view, object, cause, plan.clone())
            })
            .and_then(|(state, _, _)| {
                engine.query_staged_state(state, |view| {
                    super::counter_distribution::refresh_after_departure(view, object, request)
                })
            });
        return Some(match refreshed {
            Ok(evaluation) => run(
                engine,
                meta,
                object,
                evaluation,
                Some(Prefix::RefreshRequest(plan)),
            ),
            Err(error) => faulted(error),
        });
    }
    if let Some(EvaluationRequest::CoordinatedLandSelection(request)) = evaluation.requests.front()
        && matches!(
            request.phase,
            CoordinatedLandSelectionPhase::ChoosePlains { creature: 0, .. }
        )
        && request.tapped.iter().any(|tap| tap.player == meta.player)
    {
        let cursor = cursor.clone();
        let updated = (|| {
            let (_, players) = super::coordinated_prefix::rebuild(
                engine,
                object,
                cursor.decision_player,
                &cursor.object_group_selections,
            )?;
            let answers = players
                .into_iter()
                .zip(&cursor.object_group_selections)
                .filter(|(player, _)| *player != meta.player)
                .map(|(player, selection)| (player, selection.objects.clone()))
                .collect();
            plan.before.push(
                super::coordinated_land_selection::receipts::remove_departed(
                    engine,
                    object,
                    meta.player,
                    &request.tapped,
                )?,
            );
            plan.before.extend_from_slice(departure);
            let cause = CauseRef::Command(meta.command_id);
            let (state, _, _) =
                engine.query_staged_state_with_cursor(engine.state.clone(), None, |view| {
                    super::stage(view, object, cause, plan.clone())
                })?;
            engine.query_staged_state(state, |view| {
                super::coordinated_prefix::rebuild_surviving_taps(view, object, answers)
            })
        })();
        let (evaluation, groups) = match updated {
            Ok(result) => result,
            Err(error) => return Some(faulted(error)),
        };
        let resumed = engine.in_flight.as_mut().expect("coordinated choice");
        resumed.object_group_selections = groups;
        resumed.refresh_hash();
        let outcome = run(
            engine,
            meta,
            object,
            evaluation,
            Some(Prefix::RefreshRequest(plan)),
        );
        if matches!(
            outcome,
            MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)
        ) {
            engine.in_flight = Some(cursor);
        }
        return Some(outcome);
    }
    plan.before.extend_from_slice(departure);
    Some(run(
        engine,
        meta,
        object,
        evaluation,
        Some(Prefix::RefreshRequest(plan)),
    ))
}

fn concede_simultaneous_sacrifice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    cursor: crate::game::in_flight::InFlightAction,
) -> MagicOutcome {
    if let Err(error) = validate(engine, &cursor) {
        return faulted(error);
    }
    let object = cursor.subject.object();
    if engine.rules_query().controller(object) == Some(meta.player) {
        let interrupted = engine.in_flight.take();
        let outcome = engine.commit(
            meta,
            crate::state::RulesSource::Rule(crate::state::RuleTag(104)),
            departure.to_vec(),
        );
        if outcome.refused() {
            engine.in_flight = interrupted;
        }
        return outcome;
    }
    let mut plan = super::resolution_prefix(engine, object);
    plan.before.extend_from_slice(departure);
    let cause = CauseRef::Command(meta.command_id);
    let evaluation = cursor
        .evaluation
        .clone()
        .expect("simultaneous sacrifice cursor");
    let refreshed = (|| {
        let state = preview_departure(engine, object, cause, &plan)?;
        let (prepared, changed) = engine.query_staged_state(state.clone(), |view| {
            simultaneous_sacrifice::prepare_after_departure(view, &evaluation)
        })?;
        let (state, captures) = if changed.is_empty() {
            (state, BTreeMap::new())
        } else {
            let (captures, information) = capture_choices(engine, changed)?;
            plan.before.splice(..0, information);
            (preview_departure(engine, object, cause, &plan)?, captures)
        };
        engine.query_staged_state(state, |view| {
            simultaneous_sacrifice::refresh_after_departure(view, evaluation, prepared, &captures)
        })
    })();
    let (evaluation, prior) = match refreshed {
        Ok(result) => result,
        Err(error) => return faulted(error),
    };
    let resumed = engine
        .in_flight
        .as_mut()
        .expect("simultaneous sacrifice cursor");
    resumed.object_group_selections = prior;
    resumed.refresh_hash();
    let outcome = run(
        engine,
        meta,
        object,
        evaluation,
        Some(Prefix::RefreshRequest(plan)),
    );
    if outcome.refused() {
        engine.in_flight = Some(cursor);
    }
    outcome
}

fn preview_departure(
    engine: &mut MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    plan: &crate::game::command::BoundaryPlan,
) -> Result<crate::state::MagicState, EngineFault> {
    let (state, _, _) =
        engine.query_staged_state_with_cursor(engine.state.clone(), None, |view| {
            super::stage(view, object, cause, plan.clone())
        })?;
    Ok(state)
}

fn capture_choices(
    engine: &MagicEngine,
    changed: BTreeSet<ObjectId>,
) -> Result<(BTreeMap<ObjectId, LastKnownId>, Vec<MagicEventKind>), EngineFault> {
    let mut captures = BTreeMap::new();
    let mut events = Vec::with_capacity(changed.len());
    let query = engine.rules_query();
    for (index, id) in changed.into_iter().enumerate() {
        let object = query
            .object(id)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        let snapshot = engine
            .state
            .last_known
            .len()
            .checked_add(index)
            .and_then(|index| u32::try_from(index).ok())
            .map(LastKnownId::from_index)
            .ok_or(EngineFault::EffectIdentity)?;
        let information = crate::state::capture_object_information(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            object,
            engine.state.next_event,
            snapshot,
        )
        .map_err(|_| EngineFault::Characteristics)?;
        captures.insert(id, snapshot);
        events.push(MagicEventKind::ObjectInformationCaptured(Box::new(
            information,
        )));
    }
    Ok((captures, events))
}
