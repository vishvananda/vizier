//! Public reveal window and the choices already made during pile resolution.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{AnalysisHandle, Context, SemanticPendingSubject, SimulationError};
use crate::MagicEngine;
use crate::game::resolution_evaluation::{
    public_library_piles, rebuild_public_library_piles_prefix,
};
use crate::state::{ObjectRole, PublicLibraryPilePhase};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingPublicLibraryPiles {
    pub subject: SemanticPendingSubject,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub controller: PlayerId,
    pub opponent_separates: bool,
    pub window: Vec<AnalysisHandle>,
    pub phase: PublicLibraryPilePhase,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingPublicLibraryPiles>, SimulationError> {
    use SimulationError::InvalidObservation as Error;
    let Some(cursor) = &engine.in_flight else {
        return Ok(None);
    };
    let Some(request) = public_library_piles::current(engine) else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer) {
        return Ok(None);
    }
    engine.validate_in_flight().map_err(|_| Error)?;
    let evaluation =
        rebuild_public_library_piles_prefix(engine, cursor.subject.object()).map_err(|_| Error)?;
    let original = public_library_piles::request(&evaluation).ok_or(Error)?;
    if (
        request.controller,
        request.count,
        request.opponent_separates,
    ) != (
        original.controller,
        original.count,
        original.opponent_separates,
    ) {
        return Err(Error);
    }
    let mut subject = super::pending_subject(cursor, context)?.ok_or(Error)?;
    if let SemanticPendingSubject::ResolutionAbility(handle) = subject
        && matches!(
            engine
                .state
                .objects()
                .get(cursor.subject.object())
                .map(|row| &row.role),
            Some(ObjectRole::Spell(_))
        )
    {
        subject = SemanticPendingSubject::ResolutionSpell(handle);
    }
    Ok(Some(SemanticPendingPublicLibraryPiles {
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        controller: request.controller,
        opponent_separates: request.opponent_separates,
        window: request
            .window
            .iter()
            .map(|object| context.bound_object(*object))
            .collect::<Result<_, _>>()?,
        phase: request.phase,
    }))
}
