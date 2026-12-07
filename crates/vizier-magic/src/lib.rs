//! Small two-player Magic vertical slice built from compiled Oracle definitions.

#[cfg(test)]
extern crate self as vizier_magic;

#[cfg(test)]
#[path = "../examples/support/discovery_artifact.rs"]
mod discovery_artifact_test;

/// The bench boards, for the node bench and the node-cost tests.
#[cfg(any(test, feature = "bench-boards"))]
#[doc(hidden)]
pub mod bench_boards;
pub mod bot_search;
mod cardpack;
mod cardpack_adventure;
mod cardpack_cast_back;
mod cardpack_entry;
#[cfg(test)]
mod cardpack_generic_hybrid_assertions;
mod cardpack_tokens;
mod game;
#[cfg(feature = "performance-harness")]
#[doc(hidden)]
pub mod performance;
pub mod recipient;
pub mod state;

pub use cardpack::{CardPack, CardPackError, CompanionDeckError, Definition};
#[doc(hidden)]
pub use game::in_flight::{
    DiscardPlacementSelection, EntryValueProgress, InFlightAction, InFlightStage, InFlightSubject,
    ObjectGroupChoiceSpec, ObjectGroupSelection, OptionalUntapProgress, PlayerChoicePurpose,
    RandomDiscardWitness, RuleReplacementProposal, RuleReplacementSelection, SuspendedManaAbility,
};
pub use game::*;
pub use state::MagicState;
pub type DefinitionId = vizier_content_magic::CardDefId;
