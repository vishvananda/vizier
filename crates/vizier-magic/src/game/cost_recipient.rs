//! "Have an opponent gain 3 life": with several opponents who can gain it, the
//! payer chooses one as the cost is paid (rules 118.9, 601.2b and 601.2h).
#![forbid(clippy::wildcard_enum_match_arm)]

use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightSubject, PlayerChoicePurpose};
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingTargetDecision,
};
use crate::state::StackChoices;
use vizier_content_magic::{AdditionalCostDefinition, NumberExpr};
use vizier_core::{PlayerId, StateRevision};

/// The opponents between whom the payer of this cast chooses. It is empty for
/// a cast without such a cost.
pub(super) fn candidates(
    engine: &MagicEngine,
    payer: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Vec<PlayerId> {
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
    if !cast {
        return Vec::new();
    }
    let amount = engine
        .additional_costs_for_subject(subject, choices)
        .into_iter()
        .flatten()
        .find_map(|cost| {
            if let AdditionalCostDefinition::GainLife {
                amount: NumberExpr::Constant(amount),
                ..
            } = cost
            {
                Some(amount)
            } else {
                None
            }
        });
    amount.map_or_else(Vec::new, |amount| {
        super::additional_cost::gain_life::recipients(engine, payer, amount)
    })
}

/// Ask the payer for the opponent before the payment, when there is more than
/// one to choose from. `None` when nothing is to be asked.
pub(super) fn ask(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<MagicOutcome> {
    // In a game of two there is nobody to choose between, and no cost is read.
    if choices.cost_recipient().is_some()
        || super::entry_values::opponents(engine, meta.player).len() < 2
    {
        return None;
    }
    let candidates = candidates(engine, meta.player, subject, choices);
    if candidates.len() < 2 {
        return None;
    }
    let previous = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject == subject);
    if previous.is_some_and(|cursor| !cursor.matches_resume_meta(meta)) {
        return Some(rejected(CommandRejection::InvalidInFlightCast));
    }
    let revision = previous.map(|cursor| cursor.decision_revision.0);
    let mut cursor = match InFlightAction::for_player_choice(
        &engine.state,
        meta,
        subject,
        meta.player,
        candidates.clone(),
        PlayerChoicePurpose::CostRecipient(choices.clone()),
    ) {
        Ok(cursor) => cursor,
        Err(error) => return Some(faulted(error)),
    };
    if let Some(revision) = revision {
        let Some(revision) = revision.checked_add(1) else {
            return Some(faulted(EngineFault::InvalidInFlightCursor));
        };
        cursor.decision_revision = StateRevision(revision);
        cursor.refresh_hash();
    }
    let pending = PendingTargetDecision {
        id: cursor.decision,
        player: meta.player,
        authority: match engine.decision_authority(meta.player) {
            Some(authority) => authority,
            None => return Some(faulted(EngineFault::InvalidInFlightCursor)),
        },
        spell: subject.object(),
        expected_revision: cursor.decision_revision,
        groups: vec![super::player_choice::pending_group(&candidates)],
    };
    engine.in_flight = Some(cursor);
    Some(MagicOutcome::Suspended(pending))
}
