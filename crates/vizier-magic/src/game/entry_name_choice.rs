//! A card name chosen as a permanent enters (CR 201.3 and 607.2d). The domain
//! is every card name, so the question lists no candidate and the engine
//! checks the named answer.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{CardNameId, NameRestriction};
use vizier_core::PlayerId;

use crate::game::in_flight::InFlightAction;
use crate::game::{MagicEngine, MagicOutcome, PendingValueDecision};

pub(super) fn pending(in_flight: &InFlightAction, authority: PlayerId) -> MagicOutcome {
    MagicOutcome::SuspendedValueChoice(decision(in_flight, authority))
}

/// The pending decision. No candidate stands for every card name.
pub(in crate::game) fn decision(
    in_flight: &InFlightAction,
    authority: PlayerId,
) -> PendingValueDecision {
    PendingValueDecision {
        id: in_flight.decision,
        player: in_flight.decision_player,
        authority,
        source: in_flight.subject.object(),
        expected_revision: in_flight.decision_revision,
        candidates: Vec::new(),
    }
}

/// Whether a card with this name satisfies the restriction. The answer is
/// that of the release, not of the cards that the match loaded (CR 201.4).
pub(in crate::game) fn admits(
    engine: &MagicEngine,
    name: CardNameId,
    restriction: NameRestriction,
) -> bool {
    engine.pack.catalog().admits_card_name(name, restriction)
}

/// The names that the restriction admits, each once and in the order of their
/// ids.
pub(in crate::game) fn names_within(
    engine: &MagicEngine,
    restriction: NameRestriction,
) -> Vec<CardNameId> {
    engine.pack.catalog().card_names_within(restriction)
}
