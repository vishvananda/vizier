//! Exhaustive identity commitment for source-less queued rule abilities.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::InherentAbilityKind;

pub(super) fn hash(kind: InherentAbilityKind, mut word: impl FnMut(u64)) {
    let tag = match kind {
        InherentAbilityKind::IncreaseSpeed => 1,
        InherentAbilityKind::MonarchDraw => 2,
        InherentAbilityKind::MonarchTransfer => 3,
        InherentAbilityKind::TakeInitiative(player) => {
            word(u64::from(player.0));
            4
        }
        InherentAbilityKind::VentureIntoUndercity => 5,
        InherentAbilityKind::Radiation => 6,
        InherentAbilityKind::Planeswalking => 86,
    };
    word(tag);
}
