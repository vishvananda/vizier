//! Bounded card-artifact codec shared by every game.
//!
//! [`Encoder`] and [`Decoder`] carry the byte format and its limits.
//! [`program`] encodes the structural program IR over the game's own leaf
//! vocabularies. Both are generic over the caller's error type, which every
//! codec failure converts into, so a game keeps one error type for its whole
//! artifact.
mod codec;
mod error;
pub mod program;
mod program_capabilities;
mod program_duration;
mod program_leaf;
mod program_predicate;
mod program_spell_change;
mod program_tags;
mod program_values;

pub use codec::{Decoder, Encoder, MAX_ARTIFACT_BYTES, MAX_SECTION_BYTES, encode_vec};
pub use error::CodecError;
pub use program_predicate::{decode_predicate, encode_predicate};

#[cfg(test)]
#[path = "codec_tests.rs"]
mod codec_tests;
