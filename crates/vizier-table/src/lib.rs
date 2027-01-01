#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! Vizier `magic-table/v1` Host and Guest Bot adapters.

pub mod bot;
pub mod cards;
pub mod events;
pub mod handles;
pub mod host;
pub mod project;
pub mod prompt;
pub mod shadow;
