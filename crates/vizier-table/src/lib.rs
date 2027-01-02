#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! Vizier at a `magic-table/v1` table.
//!
//! [`session::TableSession`] puts a table on top of an engine that the caller
//! owns. [`host::VizierTableHost`] is a whole host engine made of it. A seat
//! can be filled with a [`bot::TableBot`], which speaks the protocol, or with
//! the small [`heuristic::HeuristicBot`] inside it.
//!
//! None of them does input or output, or reads a clock. The `native` feature,
//! on by default, adds the message loops and the two binaries.
//!
//! # Handles during mulligans
//!
//! All players declare their mulligans before anyone takes one (rule 103.5),
//! so a hand keeps its handles until it is shuffled away. The conformance tool
//! of magic-table looks for new handles right after the declaration and
//! reports the old ones as reused.

mod answer;
pub mod bot;
pub mod cards;
mod decision_kind;
mod events;
mod handles;
pub mod heuristic;
pub mod host;
#[cfg(feature = "native")]
pub mod native;
mod project;
mod prompt;
pub mod session;
