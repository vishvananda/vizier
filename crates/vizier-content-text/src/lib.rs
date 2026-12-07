//! Game-independent rules-text construction and source parsing primitives.
mod ability;
mod ability_spec;
pub mod binary_choice;
pub mod characteristics;
pub mod counter_or_token;
mod cursor;
mod decode;
pub mod mode;
mod program;
mod reminder;
mod segment;
mod token;
pub use ability::{AbilityAst, AbilityVocabulary};
pub use ability_spec::{
    AbilityKind, AbilitySpec, GrantedAbility, NormalizationVocabulary, SpellParts, StaticParts,
};
pub use cursor::ClauseCursor;
pub use decode::{ProgramDecoder, ProgramShapeError};
pub use mode::CompiledMode;
pub use program::{
    IntegerOperand, draw_operations, draw_program, draw_program_for, life_change_operations,
};
pub use reminder::{ReminderError, strip_reminders};
pub use segment::{Continuation, JoinRule, LinePattern, source_clauses};
pub use token::{TextToken, TokenBuilder};
#[cfg(test)]
mod tests;

#[cfg(test)]
mod ability_spec_tests;

#[cfg(test)]
mod decode_tests;

pub mod evidence;

#[cfg(test)]
mod evidence_tests;

pub mod round_trip;
#[cfg(test)]
mod round_trip_tests;

pub mod syntax;
pub mod syntax_binding;
#[cfg(test)]
mod syntax_binding_tests;
#[cfg(test)]
mod syntax_tests;

pub mod compilation;
#[cfg(test)]
mod compilation_tests;

pub mod catalog;
pub mod catalog_compilation;
#[cfg(test)]
mod catalog_compilation_tests;
#[cfg(test)]
mod catalog_tests;

pub mod vocabulary;
#[cfg(test)]
mod vocabulary_tests;

pub mod syntax_evidence;
#[cfg(test)]
mod syntax_evidence_tests;

pub mod syntax_evidence_json;

pub mod cardinal;
#[cfg(test)]
mod cardinal_tests;

pub mod number;

#[cfg(test)]
mod number_tests;

pub mod cost;

pub mod effect;

#[cfg(test)]
mod effect_tests;

#[cfg(test)]
mod mode_tests;

pub mod gap;
pub mod grammar;
pub mod selection;
#[cfg(test)]
mod selection_tests;
pub mod top_region_move;
#[cfg(test)]
mod top_region_move_tests;

pub mod sequence;
pub mod shape;
#[cfg(test)]
mod shape_tests;
