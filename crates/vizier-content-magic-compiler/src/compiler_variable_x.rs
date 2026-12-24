//! Standalone Oracle clauses that constrain a spell's X rather than describe
//! an effect. Each one attaches a typed constraint to the face's spell ability
//! instead of compiling to its own ability.

use crate::{VariableDefinition, VariableMaximum};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct VariableConstraints {
    pub(super) maximum: Option<VariableMaximum>,
    pub(super) definition: Option<VariableDefinition>,
}

impl VariableConstraints {}

#[path = "compiler_variable_syntax.rs"]
pub(crate) mod syntax;
