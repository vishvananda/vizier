//! Carry the parent procedure through ordinary cast announcement choices.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::{
    MagicEngine,
    in_flight::{InFlightAction, InFlightSubject},
};
use crate::state::ProgramEvaluation;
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
    let request = super::discover::pending(&evaluation)?;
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
    Some(super::discover::pending(&recover(engine, subject)?)?.player)
}

pub(in crate::game) fn public(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    cursor
        .evaluation
        .as_ref()
        .is_some_and(|evaluation| recover(engine, cursor.subject).as_ref() == Some(evaluation))
}
