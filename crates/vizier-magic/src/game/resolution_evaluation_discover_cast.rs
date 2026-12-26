//! Carry the parent procedure through ordinary cast announcement choices.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::{
    MagicEngine,
    in_flight::{InFlightAction, InFlightSubject},
};
use crate::state::{EvaluationRequest, ProgramEvaluation};
use vizier_core::PlayerId;

fn recover(engine: &MagicEngine, subject: InFlightSubject) -> Option<ProgramEvaluation> {
    if !matches!(
        subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) {
        return None;
    }
    let parent = engine.active_flow().stack.live_resolving()?;
    let evaluation = super::discover::rebuild_direct(engine, parent).ok()?;
    let Some(EvaluationRequest::Discover(request)) = evaluation.requests.front() else {
        return None;
    };
    let mut view = engine.clone();
    let mut cursor = InFlightAction::for_payment_cast_subject_with_player(
        &engine.state,
        crate::game::MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: vizier_core::ClientCommandId(0),
            actor: vizier_core::ActorId(u64::from(request.player.0)),
            player: request.player,
            base_revision: engine.state.revision,
            origin: crate::game::CommandOrigin::Player,
        },
        subject,
        request.player,
        crate::state::StackChoices::default(),
    )
    .ok()?;
    cursor.evaluation = Some(evaluation.clone());
    view.in_flight = Some(cursor);
    (crate::game::cascade::cast_context(&view, subject.object(), request.player) == Some(parent))
        .then_some(evaluation)
}

pub(in crate::game) fn attach(engine: &MagicEngine, cursor: &mut InFlightAction) {
    if !matches!(
        cursor.subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) {
        return;
    }
    if let Some(evaluation) =
        super::discover::evaluation(engine).or_else(|| recover(engine, cursor.subject))
    {
        cursor.evaluation = Some(evaluation);
        cursor.refresh_hash();
    }
}

pub(in crate::game) fn player(engine: &MagicEngine, subject: InFlightSubject) -> Option<PlayerId> {
    match recover(engine, subject)?.requests.front()? {
        EvaluationRequest::Discover(request) => Some(request.player),
        EvaluationRequest::Vote(_)
        | EvaluationRequest::Clash(_)
        | EvaluationRequest::CloakSubset(_)
        | EvaluationRequest::Populate(_)
        | EvaluationRequest::BasicLandSearch(_)
        | EvaluationRequest::RegionCardMove(_)
        | EvaluationRequest::Proliferate(_)
        | EvaluationRequest::AttackingCopies(_)
        | EvaluationRequest::ValueChoice(_)
        | EvaluationRequest::AdjustExistingCounters(_)
        | EvaluationRequest::Draw(_)
        | EvaluationRequest::Discard(_)
        | EvaluationRequest::ConniveDiscard(_)
        | EvaluationRequest::ConniveCounter(_)
        | EvaluationRequest::ObjectSelection(_)
        | EvaluationRequest::BoundedPlayerDraws(_)
        | EvaluationRequest::PublicLibraryPiles(_)
        | EvaluationRequest::CounterDistribution(_)
        | EvaluationRequest::StackCopy(_)
        | EvaluationRequest::CounterChoice(_)
        | EvaluationRequest::SimultaneousSacrifice(_)
        | EvaluationRequest::PlayersObjectSelection(_)
        | EvaluationRequest::PhaseOutSubset(_)
        | EvaluationRequest::MiracleReveal { .. }
        | EvaluationRequest::SourceChoice(_)
        | EvaluationRequest::Damage(_)
        | EvaluationRequest::CoordinatedLandSelection(_)
        | EvaluationRequest::LibraryTopChoice(_)
        | EvaluationRequest::Scry(_)
        | EvaluationRequest::OutsideCard(_)
        | EvaluationRequest::ManaPayment(_)
        | EvaluationRequest::CounterPayment(_)
        | EvaluationRequest::PerformBlight(_)
        | EvaluationRequest::EntryDevour(_)
        | EvaluationRequest::EntryInteger(_)
        | EvaluationRequest::Venture(_)
        | EvaluationRequest::DrawCast(_)
        | EvaluationRequest::ResourcePayment(_)
        | EvaluationRequest::CalledCoinSeries(_)
        | EvaluationRequest::LibraryMillWalk(_)
        | EvaluationRequest::ObjectCoinFlips(_)
        | EvaluationRequest::RandomHandLife(_) => None,
    }
}

pub(in crate::game) fn public(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    cursor
        .evaluation
        .as_ref()
        .is_some_and(|evaluation| recover(engine, cursor.subject).as_ref() == Some(evaluation))
}
