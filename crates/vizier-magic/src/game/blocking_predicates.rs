//! Shared leaf rules; readers own how the required typed facts are obtained.

use vizier_core::PlayerId;

#[derive(Debug, Clone, Copy)]
pub(super) struct BlockerFacts {
    pub controller: PlayerId,
    pub is_creature: bool,
    pub tapped: bool,
    pub phased_out: bool,
}

#[must_use]
pub(super) fn blocker_available(
    facts: BlockerFacts,
    player: PlayerId,
    prohibited: impl FnOnce() -> bool,
) -> bool {
    facts.controller == player
        && facts.is_creature
        && !facts.tapped
        && !facts.phased_out
        && !prohibited()
}

/// Menace (CR 702.111a): an attacking creature with menace can't be blocked
/// except by two or more creatures. Leaving it unblocked stays legal.
#[must_use]
pub(super) fn menace_allows_block_count(
    blockers: usize,
    attacker_menace: impl FnOnce() -> bool,
) -> bool {
    blockers == 0 || blockers >= 2 || !attacker_menace()
}

#[must_use]
pub(super) fn flying_allows_block(
    attacker_flying: bool,
    blocker_flying: impl FnOnce() -> bool,
    reach: impl FnOnce() -> bool,
) -> bool {
    !attacker_flying || blocker_flying() || reach()
}
