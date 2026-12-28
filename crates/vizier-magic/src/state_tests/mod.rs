//! Engine- and CardPack-backed state tests relocated from `vizier-magic-state`.
#![allow(
    clippy::wildcard_imports,
    reason = "test harness mirrors the former state module namespace"
)]

use crate::state::*;
use vizier_core::{Hash256, ObjectId};

mod characteristics;
mod engine_unit_tests;
pub(crate) mod event_tests;
mod hash_key_tests;
mod instance_access_tests;
mod static_contribution_source_refresh_tests;
mod subgame_event_tests;
mod transition_tests;

mod commander {
    use crate::state::commander::*;
    use crate::state::*;
    use vizier_core::{ObjectId, PlayerId};
    pub(crate) mod tests;
}
pub(crate) use commander::tests as commander_tests;
