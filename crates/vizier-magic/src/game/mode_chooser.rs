//! The mode of a spell that an opponent chooses (rule 700.2e). The cast hands
//! that one decision to the opponent and takes it back with the answer. With
//! several opponents the caster first names one of them.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, PlayerChoicePurpose};
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingTargetDecision,
};
use crate::state::{ModeId, StackChoices};
use vizier_content_magic::ModeChooser;
use vizier_core::{DecisionId, ObjectId, PlayerId, StateRevision};

/// Whether an opponent chooses the mode of this cast.
pub(super) fn by_opponent(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    let cast = match subject {
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_) => true,
        InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => false,
    };
    cast && engine
        .ability_for_subject(subject)
        .and_then(|ability| ability.mode_choice.as_ref())
        .is_some_and(|choice| match choice.chooser {
            ModeChooser::Opponent => true,
            ModeChooser::Controller | ModeChooser::Random => false,
        })
}

/// The players who can choose for `caster`. The work is one pass over the
/// players.
pub(super) fn candidates(engine: &MagicEngine, caster: PlayerId) -> Vec<PlayerId> {
    engine.gift_opponents(caster)
}

/// Whether the mode decision of this cursor is with the other player.
pub(super) fn handed(cursor: &InFlightAction) -> bool {
    matches!(cursor.stage, InFlightStage::Modes { .. })
        && cursor.decision_player != cursor.meta.player
        && cursor.cast_choices.mode_chooser() == Some(cursor.decision_player)
}

/// The card that the other player decides for. A spell moves to the stack
/// before its modes are chosen (rule 601.2a), so that player sees it.
pub(super) fn shown_card(engine: &MagicEngine, viewer: PlayerId) -> Option<ObjectId> {
    let cursor = engine.in_flight.as_ref()?;
    (handed(cursor) && engine.decision_authority(cursor.decision_player) == Some(viewer))
        .then(|| cursor.subject.object())
}

/// Ask the caster which opponent chooses. The retained choices wait with the
/// question.
pub(super) fn elect(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
) -> MagicOutcome {
    let candidates = candidates(engine, meta.player);
    if candidates.is_empty() {
        return rejected(CommandRejection::NoLegalTargets);
    }
    let previous = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject == subject);
    let choices = previous.map_or_else(StackChoices::default, |cursor| cursor.cast_choices.clone());
    let revision = previous.map(|cursor| cursor.decision_revision.0);
    let mut cursor = match InFlightAction::for_player_choice(
        &engine.state,
        meta,
        subject,
        meta.player,
        candidates.clone(),
        PlayerChoicePurpose::ModeChooser(choices),
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    if let Some(revision) = revision {
        let Some(revision) = revision.checked_add(1) else {
            return faulted(EngineFault::InvalidInFlightCursor);
        };
        cursor.decision_revision = StateRevision(revision);
        cursor.refresh_hash();
    }
    let pending = PendingTargetDecision {
        id: cursor.decision,
        player: meta.player,
        authority: match engine.decision_authority(meta.player) {
            Some(authority) => authority,
            None => return faulted(EngineFault::InvalidInFlightCursor),
        },
        spell: subject.object(),
        expected_revision: cursor.decision_revision,
        groups: vec![super::player_choice::pending_group(&candidates)],
    };
    engine.in_flight = Some(cursor);
    MagicOutcome::Suspended(pending)
}

/// Take the decision back and continue the cast as its caster. A refused
/// answer leaves the decision with the other player.
pub(super) fn take_back(
    engine: &mut MagicEngine,
    decision_id: DecisionId,
    decision_revision: StateRevision,
    selections: &[ModeId],
) -> MagicOutcome {
    let original = engine.in_flight.clone();
    let Some(cursor) = engine.in_flight.as_mut() else {
        return rejected(CommandRejection::IllegalModeDecision);
    };
    let caster = cursor.meta;
    cursor.decision_player = caster.player;
    cursor.refresh_hash();
    let outcome =
        engine.apply_mode_choice(caster, decision_id, decision_revision, Some(selections));
    if matches!(
        outcome,
        MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
    ) {
        engine.in_flight = original;
    }
    outcome
}
