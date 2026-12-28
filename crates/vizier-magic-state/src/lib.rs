//! Authoritative Magic game state, event journal, transitions, and
//! memoized characteristic derivation.
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::return_self_not_must_use,
    reason = "internal workspace state crate whose crate-internal helpers are exposed to vizier-magic"
)]

pub mod counter_kind;
#[doc(hidden)]
pub mod exile_record;
#[doc(hidden)]
pub mod graveyard_exile_rule;
#[doc(hidden)]
pub mod primitives;
pub mod state;

pub use primitives::{
    CommandOrigin, DamageAffected, MAX_ENUMERATED_OBJECT_CANDIDATES, RandomDiscardWitness,
    StateRuleHost,
};
pub use state::MagicState;
