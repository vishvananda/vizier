//! Private, ordered bottom-card decisions after a committed mulligan round.

use vizier_core::PlayerId;

use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::state::{
    MagicEventKind, ObjectRole, OpeningHandStatus, RegionPlacement, ZoneChangeRequest, ZoneKind,
};

pub(super) fn current_choice(engine: &MagicEngine) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    if let Some(choice) = super::opening_battlefield::current_choice(&engine.state, &engine.pack) {
        return Some(choice);
    }
    if !super::turn::opening_hands_pending(&engine.state) {
        return None;
    }
    let player = super::mulligan::players(&engine.state)
        .into_iter()
        .find(|player| {
            engine.active_game().players[player].opening_hand.status == OpeningHandStatus::Bottoming
        })?;
    let mut candidates = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .to_vec();
    candidates.sort_unstable();
    let count = engine.active_game().players[&player]
        .opening_hand
        .bottom_count()
        .min(u32::try_from(candidates.len()).expect("bounded hand"));
    Some((
        player,
        ObjectGroupChoiceSpec {
            source: None,
            kind: ObjectGroupChoiceKind::OpeningHandBottom,
            minimum: count,
            maximum: count,
            ordered: true,
            candidates,
        },
    ))
}

pub(super) fn begin_pending(
    engine: &mut MagicEngine,
    mut meta: MagicCommandMeta,
) -> Result<bool, EngineFault> {
    if engine.in_flight.is_some() {
        return Ok(false);
    }
    let Some((player, choice)) = current_choice(engine) else {
        return Ok(false);
    };
    meta.base_revision = engine.state.revision;
    engine.in_flight = Some(InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        player,
        InFlightSubject::OpeningHand,
        choice,
    )?);
    Ok(true)
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    if !matches!(&command, MagicCommand::ChooseObjectGroup { .. }) {
        return faulted(EngineFault::DecisionRouting);
    }
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    let outcome = execute_choice(engine, meta, &command);
    // Invalid resumes must leave the durable pending transaction unchanged.
    // The shared executor returns Rejected only before accepting a selection;
    // accepted execution (including a boundary fault) retains normal journaling.
    if matches!(outcome, MagicOutcome::Rejected(_)) {
        return outcome;
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}

/// Executes a newly initialized hypothetical pending choice. The analysis
/// owner supplies a one-shot, state-fenced capability; live callers always use
/// `resume` and its durable idempotency validation above.
pub(in crate::game) fn execute_semantic_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: &MagicCommand,
) -> MagicOutcome {
    execute_choice(engine, meta, command)
}

fn execute_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: &MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        objects,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let Some((player, expected)) = current_choice(engine) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let valid_stage = matches!(&cursor.stage, InFlightStage::ObjectGroupChoice {
        source, kind, minimum, maximum, ordered, candidates,
    } if *source == expected.source && *kind == expected.kind && *minimum == expected.minimum
        && *maximum == expected.maximum && *ordered == expected.ordered && *candidates == expected.candidates);
    if cursor.subject != InFlightSubject::OpeningHand
        || !valid_stage
        || player != meta.player
        || cursor.decision_player != player
        || !cursor.matches_resume_meta(meta)
        || cursor.decision != *decision_id
        || cursor.decision_revision != *decision_revision
        || cursor.validate_fence_in(engine).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine
        .in_flight
        .take()
        .expect("validated opening-hand choice");
    if cursor.select_object_group(objects.clone()).is_err() {
        engine.in_flight = Some(cursor);
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let events = if expected.kind == ObjectGroupChoiceKind::PutPermanentFromHand {
        super::opening_battlefield::events(engine, player, objects)
    } else {
        bottom_events(engine, player, objects)
    };
    let outcome = match events {
        Ok(events) => engine.commit_opening_hand(
            cursor.meta,
            crate::state::RulesSource::Rule(crate::state::RuleTag(10)),
            events,
        ),
        Err(error) => faulted(error),
    };
    if matches!(outcome, MagicOutcome::Faulted(_)) {
        engine.in_flight = Some(cursor);
    }
    outcome
}

fn bottom_events(
    engine: &MagicEngine,
    player: PlayerId,
    objects: &[vizier_core::ObjectId],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let library = engine.location(ZoneKind::Library, Some(player));
    // Selection order is top to bottom within the group. Inserting each card
    // at Bottom leaves the last selected card deepest in a TopAtEnd library.
    let requests = objects
        .iter()
        .map(|object| {
            ZoneChangeRequest::move_to(
                *object,
                engine.state.active_game_id(),
                library,
                RegionPlacement::Bottom,
                ObjectRole::ZoneCard,
            )
        })
        .collect::<Vec<_>>();
    let before = engine.active_game().players[&player].opening_hand;
    let mut after = before;
    after.status = OpeningHandStatus::Deciding;
    let zone_event = super::opening_hands::zone_event(&engine.state, engine, &requests)?;
    let MagicEventKind::ZoneChanged(batch) = &zone_event else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let movements = requests
        .iter()
        .map(|request| {
            let transition = batch
                .transitions
                .iter()
                .find(|transition| transition.old_object == request.object)
                .ok_or(EngineFault::InvalidResolutionEffect)?;
            let [successor] = transition.successors.as_slice() else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            Ok((request, successor.object.id))
        })
        .collect::<Result<Vec<_>, EngineFault>>()?;
    let knowledge = super::knowledge::moved_objects_mutation_with(
        engine.rules_query(),
        &crate::state::RulesSource::Rule(crate::state::RuleTag(10)),
        player,
        &movements,
        &super::knowledge::ObjectKnowledgeSpec::SELECTED_POSITION,
    )?;
    let mut events = vec![zone_event];
    if let Some(knowledge) = knowledge {
        events.push(knowledge);
    }
    events.push(MagicEventKind::OpeningHandChanged {
        game: engine.state.active_game_id(),
        player,
        before,
        after,
    });
    Ok(events)
}
