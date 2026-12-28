//! Re-export of the authoritative Magic state crate plus `CardPack`-bound
//! content validation convenience wrappers.

pub use vizier_magic_state::state::*;

#[cfg(test)]
#[path = "state_tests/mod.rs"]
mod state_tests;
#[cfg(test)]
pub(crate) use state_tests::event_tests;
#[cfg(test)]
#[allow(
    hidden_glob_reexports,
    reason = "test harness extends commander with engine-backed tests"
)]
pub(crate) mod commander {
    pub(crate) use super::state_tests::commander_tests as tests;
    pub use vizier_magic_state::state::commander::*;
}

/// Checks every content-backed reference against the match's frozen cardpack.
///
/// # Errors
///
/// Returns a typed error for a mismatched header or an unknown content ID.
pub fn validate_pinned_content(
    state: &MagicState,
    pack: &crate::CardPack,
) -> Result<(), StateContentError> {
    validate_pinned_content_with(
        state,
        pack.catalog(),
        pack.canonical_hash(),
        pack.ruleset().hash(),
        |id| pack.physical_card(id).is_some(),
    )
}
