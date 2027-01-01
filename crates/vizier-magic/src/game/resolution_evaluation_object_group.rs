//! Authenticate an evaluated group answer and continue at its saved instruction.

use std::collections::BTreeSet;

use crate::game::command::{faulted, rejected};
use crate::game::in_flight::{InFlightAction, InFlightStage, ObjectGroupChoiceSpec};
use crate::game::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
};
use crate::state::EvaluationRequest;

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    super::object_selection::pending(engine)
        || super::simultaneous_sacrifice::pending(engine)
        || super::players_selection::pending(engine)
        || super::voting::pending(engine)
        || super::region_card_move::pending(engine)
        || super::devour::pending(engine)
        || crate::game::miracle::draw::evaluated_pending(engine)
        || super::clash::pending(engine)
        || super::resource_payment::pending(engine)
        || super::basic_land_search::pending(engine)
        || super::explore::pending(engine)
        || super::library_top::pending(engine)
        || super::scry::pending(engine)
        || super::coordinated_land_selection::pending(engine)
        || super::phase_out::pending(engine)
        || super::public_library_piles::current(engine).is_some()
}

pub(in crate::game) fn sorts_candidate_handles(engine: &MagicEngine, ordered: bool) -> bool {
    super::object_selection::pending(engine)
        || (!ordered && super::simultaneous_sacrifice::pending(engine))
        || super::players_selection::pending(engine)
        || super::library_top::pending(engine)
        || super::basic_land_search::pending(engine)
        || super::region_card_move::pending(engine)
}

/// Every prior answer's player comes from the pinned production request.
#[forbid(clippy::wildcard_enum_match_arm)]
pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    chooser: vizier_core::PlayerId,
    kind: crate::ObjectGroupChoiceKind,
    prior: &[crate::game::in_flight::ObjectGroupSelection],
) -> Result<(crate::state::ProgramEvaluation, Vec<vizier_core::PlayerId>), EngineFault> {
    use crate::ObjectGroupChoiceKind as Kind;
    match kind {
        Kind::PlayerOrPlaneswalker => {
            if !prior.is_empty() {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            Ok((
                super::selection_prefix::rebuild(engine, object, chooser)?,
                Vec::new(),
            ))
        }
        Kind::PhaseOutSubset => {
            if !prior.is_empty() {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            Ok((
                super::rebuild_phase_out_prefix(engine, object, chooser)?,
                Vec::new(),
            ))
        }
        Kind::CoordinatedLandSelection => {
            super::coordinated_prefix::rebuild(engine, object, chooser, prior)
        }
        Kind::LibrarySelection if super::players_selection::supports(engine, object) => {
            super::players_selection::rebuild(engine, object, chooser, prior)
        }
        Kind::CleanupDiscard | Kind::LibrarySelection => {
            let evaluation =
                super::request_prefix::rebuild_library_choice(engine, object, chooser, prior)?;
            Ok((evaluation, vec![chooser; prior.len()]))
        }
        Kind::MiracleReveal => {
            if !prior.is_empty() {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            Ok((
                crate::game::miracle::draw::prefix::rebuild(engine, object, chooser)?,
                Vec::new(),
            ))
        }
        Kind::SacrificePermanents if super::simultaneous_sacrifice::supports(engine, object) => {
            super::simultaneous_sacrifice::rebuild(engine, object, chooser, prior)
        }
        Kind::SacrificePermanents | Kind::RevealHandCards => {
            super::devour::public::rebuild(engine, object, chooser, prior, &[])
        }
        Kind::CostPayment
        | Kind::OpeningHandBottom
        | Kind::PutPermanentFromHand
        | Kind::CommanderReturn
        | Kind::FaceUpHost => Err(EngineFault::InvalidInFlightChoices),
    }
}

fn expected(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    match cursor
        .evaluation
        .as_ref()
        .and_then(|evaluation| evaluation.requests.front())
    {
        Some(EvaluationRequest::MiracleReveal { card, .. }) => {
            crate::game::miracle::draw::validate(engine, cursor, *card)?;
            crate::game::miracle::draw::choice(engine.rules_query(), &engine.pack, *card)
        }
        Some(EvaluationRequest::ObjectSelection(request)) => {
            super::object_selection::validate(engine, cursor, request)?;
            super::object_selection::choice(engine, cursor.subject.object(), request)
        }
        Some(EvaluationRequest::SimultaneousSacrifice(_)) => {
            super::simultaneous_sacrifice::group(engine, cursor)
        }
        Some(EvaluationRequest::PlayersObjectSelection(_)) => {
            super::players_selection::group(engine, cursor)
        }
        Some(EvaluationRequest::PublicLibraryPiles(_)) => {
            super::public_library_piles::group(engine, cursor)
        }
        Some(EvaluationRequest::Vote(_)) => {
            super::voting::validate(engine, cursor)?;
            super::voting::current_choice(engine, cursor.subject.object())
                .map(|(_, choice)| choice)
                .ok_or(EngineFault::InvalidInFlightChoices)
        }
        Some(EvaluationRequest::Clash(_)) => {
            super::clash::validate(engine, cursor)?;
            super::clash::current_choice(engine, cursor.subject.object())
                .map(|(_, choice)| choice)
                .ok_or(EngineFault::InvalidInFlightChoices)
        }
        Some(EvaluationRequest::Discover(_)) => Err(EngineFault::InvalidInFlightCursor),
        Some(EvaluationRequest::ResourcePayment(request)) => {
            super::resource_payment::validate(engine, cursor, *request)?;
            super::resource_payment::choice(engine, cursor.subject.object(), *request)
        }
        Some(EvaluationRequest::RegionCardMove(request)) => {
            super::region_card_move::validate(engine, cursor, *request)?;
            super::region_card_move::choice(engine, cursor.subject.object(), *request)
        }
        Some(EvaluationRequest::BasicLandSearch(request)) => {
            super::basic_land_search::validate(engine, cursor, *request)?;
            Ok(super::basic_land_search::choice(
                engine,
                cursor.subject.object(),
                *request,
            ))
        }
        Some(EvaluationRequest::LibraryTopChoice(request)) => {
            super::library_top::validate(engine, cursor, *request)?;
            super::library_top::current_choice(engine, cursor.subject.object())
                .map(|(_, choice)| choice)
                .ok_or(EngineFault::InvalidInFlightChoices)
        }
        Some(EvaluationRequest::Scry(request)) => {
            if super::explore::is_explore(
                engine,
                cursor
                    .evaluation
                    .as_ref()
                    .ok_or(EngineFault::InvalidInFlightCursor)?,
            ) {
                super::explore::validate(engine, cursor, request)?;
                super::explore::current_choice(engine, cursor.subject.object())
                    .map(|(_, choice)| choice)
                    .ok_or(EngineFault::InvalidInFlightChoices)
            } else {
                super::scry::validate(engine, cursor, request)?;
                super::scry::current_choice(engine, cursor.subject.object())
                    .map(|(_, choice)| choice)
                    .ok_or(EngineFault::InvalidInFlightChoices)
            }
        }
        Some(EvaluationRequest::CoordinatedLandSelection(request)) => {
            super::coordinated_land_selection::validate_choice(engine, cursor)?;
            super::coordinated_land_selection::expected_choice(engine, cursor, request)
                .map(|(_, choice)| choice)
        }
        Some(EvaluationRequest::PhaseOutSubset(request)) => {
            super::phase_out::validate(engine, cursor, request)?;
            let InFlightStage::ObjectGroupChoice {
                source,
                kind,
                minimum,
                maximum,
                ordered,
                candidates,
            } = &cursor.stage
            else {
                return Err(EngineFault::InvalidInFlightChoices);
            };
            Ok(ObjectGroupChoiceSpec {
                source: *source,
                kind: *kind,
                minimum: *minimum,
                maximum: *maximum,
                ordered: *ordered,
                candidates: candidates.clone(),
            })
        }
        _ => Err(EngineFault::InvalidInFlightChoices),
    }
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        ref objects,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, origin_meta) = match engine.stored_resume(meta, &command) {
        Ok((key, stored)) => (key, stored.meta),
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(mut cursor) = engine.in_flight.clone() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let Ok(expected) = expected(engine, &cursor) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    if !cursor.matches_resume_meta(meta)
        || cursor.decision_player != meta.player
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || cursor.validate_fence_in(engine).is_err()
        || objects.len() < usize::try_from(expected.minimum).unwrap_or(usize::MAX)
        || objects.len() > usize::try_from(expected.maximum).unwrap_or(usize::MAX)
        || objects
            .iter()
            .any(|object| !expected.candidates.contains(object))
        || objects.iter().collect::<BTreeSet<_>>().len() != objects.len()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    if let Some(EvaluationRequest::ObjectSelection(request)) = cursor
        .evaluation
        .as_ref()
        .and_then(|evaluation| evaluation.requests.front())
        && !super::object_selection::answer_meets_condition(engine, request, objects)
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    if let Some(EvaluationRequest::PlayersObjectSelection(request)) = cursor
        .evaluation
        .as_ref()
        .and_then(|evaluation| evaluation.requests.front())
        && !super::players_selection::answer_meets_condition(engine, request, objects)
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    // A pile request retains its own mask instead of a generic group history.
    if super::public_library_piles::request(&evaluation).is_none()
        && super::simultaneous_sacrifice::retained_slots(&cursor).is_none()
        && let Err(error) = cursor.select_object_group(objects.clone())
    {
        return faulted(error);
    }
    let subject = cursor.subject.object();
    if matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::MiracleReveal { .. })
    ) {
        let initial =
            match crate::game::miracle::draw::apply_answer(engine, &mut evaluation, objects) {
                Ok(initial) => initial,
                Err(e) => return faulted(e),
            };
        cursor.refresh_hash();
        engine.in_flight = Some(cursor);
        let outcome = super::run(
            engine,
            origin_meta,
            subject,
            evaluation,
            Some(super::Prefix::FinishInitial(initial)),
        );
        return engine.record_resumed_outcome(key, meta, command, outcome);
    }
    let request_count = evaluation.requests.len();
    let moves_selected_cards = matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::RegionCardMove(_) | EvaluationRequest::BasicLandSearch(_))
    );
    let prefix = match evaluation.requests.front() {
        Some(EvaluationRequest::ResourcePayment(_)) => {
            super::resource_payment::apply_answer(engine, subject, &mut evaluation, objects)
        }
        Some(EvaluationRequest::RegionCardMove(_)) => {
            super::region_card_move::apply_answer(engine, &mut evaluation, objects)
        }
        Some(EvaluationRequest::BasicLandSearch(_)) => {
            super::basic_land_search::apply_answer(engine, &mut evaluation, objects)
        }
        Some(EvaluationRequest::LibraryTopChoice(_)) => {
            super::library_top::apply_answer(engine, &mut evaluation, objects)
        }
        Some(EvaluationRequest::Scry(_)) => {
            if super::explore::is_explore(engine, &evaluation) {
                super::explore::apply_answer(engine, &mut evaluation, objects)
            } else {
                super::scry::apply_answer(engine, &mut evaluation, objects)
            }
        }
        Some(EvaluationRequest::ObjectSelection(_)) => {
            super::object_selection::apply_answer(engine, &mut evaluation, objects)
        }
        Some(EvaluationRequest::SimultaneousSacrifice(_)) => {
            super::simultaneous_sacrifice::apply_answer(engine, subject, &mut evaluation, objects)
        }
        Some(EvaluationRequest::PlayersObjectSelection(_)) => {
            super::players_selection::apply_answer(engine, subject, &mut evaluation, objects)
        }
        Some(EvaluationRequest::PublicLibraryPiles(_)) => {
            super::public_library_piles::apply_group(engine, &mut evaluation, objects)
        }
        Some(EvaluationRequest::Vote(_)) => super::voting::apply_objects(&mut evaluation, objects)
            .map(|()| super::resolution_prefix(engine, subject)),
        Some(EvaluationRequest::Clash(_)) => super::clash::apply_answer(&mut evaluation, objects)
            .map(|()| super::resolution_prefix(engine, subject)),
        Some(EvaluationRequest::CoordinatedLandSelection(_)) => {
            super::coordinated_land_selection::apply_answer(&mut evaluation, objects)
                .map(|()| super::resolution_prefix(engine, subject))
        }
        Some(EvaluationRequest::PhaseOutSubset(_)) => {
            super::phase_out::apply_answer(engine, &mut evaluation, objects)
        }
        _ => Err(EngineFault::InvalidInFlightCursor),
    };
    let prefix = match prefix {
        Ok(plan) => plan,
        Err(error) => return faulted(error),
    };
    // A consumed selection whose entrants have a question asks it first. Both
    // selections replay on a recipient root; the others refuse the question.
    let held = if moves_selected_cards && evaluation.requests.len() < request_count {
        match super::entry_recorded::hold_selected(engine, &mut evaluation, &prefix) {
            Ok(held) => held,
            Err(error) => return faulted(error),
        }
    } else {
        false
    };
    cursor.evaluation = Some(evaluation.clone());
    if held {
        // The held entry records the selection; its question starts without it.
        cursor.object_group_selections.clear();
    }
    cursor.refresh_hash();
    // The command owner persists across choices, even when another player
    // supplies the answer. Work checkpoints bind that original receipt.
    engine.in_flight = Some(cursor);
    if held {
        let outcome = super::run(engine, origin_meta, subject, evaluation, None);
        return engine.record_resumed_outcome(key, meta, command, outcome);
    }
    let prefix = if matches!(
        evaluation.requests.front(),
        Some(
            EvaluationRequest::Vote(_)
                | EvaluationRequest::Clash(_)
                | EvaluationRequest::CoordinatedLandSelection(_)
                | EvaluationRequest::Bidding(_)
                | EvaluationRequest::BoundedPlayerDraws(_)
                | EvaluationRequest::PublicLibraryPiles(_)
                | EvaluationRequest::CounterDistribution(_)
                | EvaluationRequest::CounterChoice(_)
                | EvaluationRequest::SimultaneousSacrifice(_)
                | EvaluationRequest::PlayersObjectSelection(_)
        )
    ) || matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::Scry(request)) if request.bottom.is_some()
    ) || (evaluation.requests.len() == request_count
        && matches!(
            evaluation.requests.front(),
            Some(EvaluationRequest::ResourcePayment(request))
                if super::resource_payment::chooses_distinct_types(*request)
        )) {
        // Keep the answers while the same request still has choices to make.
        super::Prefix::RefreshRequest(prefix)
    } else {
        super::Prefix::FinishRequest(prefix)
    };
    let outcome = super::run(engine, origin_meta, subject, evaluation, Some(prefix));
    engine.record_resumed_outcome(key, meta, command, outcome)
}

pub(super) fn matches_stage(stage: &InFlightStage, choice: &ObjectGroupChoiceSpec) -> bool {
    matches!(stage, InFlightStage::ObjectGroupChoice { source, kind, minimum, maximum, ordered, candidates }
        if *source == choice.source && *kind == choice.kind && *minimum == choice.minimum
            && *maximum == choice.maximum && *ordered == choice.ordered && *candidates == choice.candidates)
}
