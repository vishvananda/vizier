//! Cold inspection of invocation operands in verified, scoped IR.

use std::collections::BTreeMap;

use crate::{ActionKind, Operation, Program};

#[path = "program_action_isolation.rs"]
mod isolation;

#[derive(Debug, PartialEq, Eq)]
pub struct ActionInvocation {
    pub kind: ActionKind,
    /// One entry per argument. Only a dominating direct integer constant is
    /// known; computed, captured, parameter and non-integer operands are None.
    pub integer_inputs: Vec<Option<i64>>,
    /// As above, but for dominating direct boolean constants.
    pub boolean_inputs: Vec<Option<bool>>,
}

#[derive(Clone, Copy)]
enum DirectConstant {
    Integer(i64),
    Boolean(bool),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ProgramInvocations {
    pub actions: Vec<ActionInvocation>,
    pub chooses: bool,
    /// Each path invokes at most one action and has no other effect-producing
    /// instruction. This does not describe effects internal to that action.
    pub actions_are_isolated: bool,
}

/// [`ProgramInvocations::actions_are_isolated`] without the actions of kind
/// `record`, which state a fact beside the one effect (rule 603.2h).
#[must_use]
pub fn actions_are_isolated_beside(program: &Program, record: ActionKind) -> bool {
    isolation::action_bound(&program.operations, Some(record)).is_some_and(|n| n <= 1)
}

/// Inspect core-action uses in an already-verified program, including branches.
///
/// This is an admission fact inventory, not evaluation or constant folding.
/// A child scope inherits direct constants but cannot leak bindings into its
/// parent or siblings. Runtime admission can interpret these typed operands
/// without decoding constants or reconstructing lexical scope itself.
#[must_use]
pub fn inspect_invocations(program: &Program) -> ProgramInvocations {
    let mut result = ProgramInvocations {
        actions_are_isolated: isolation::action_bound(&program.operations, None)
            .is_some_and(|n| n <= 1),
        ..ProgramInvocations::default()
    };
    let mut scopes = vec![(program.operations.as_slice(), BTreeMap::new())];
    while let Some((remaining, constants)) = scopes.last_mut() {
        let Some((operation, rest)) = remaining.split_first() else {
            scopes.pop();
            continue;
        };
        *remaining = rest;
        match operation {
            Operation::ConstInt { out, value } => {
                constants.insert(out.index, DirectConstant::Integer(*value));
            }
            Operation::ConstBool { out, value } => {
                constants.insert(out.index, DirectConstant::Boolean(*value));
            }
            Operation::Choose { .. } | Operation::ChooseOutsideCard { .. } => {
                result.chooses = true;
            }
            // A spell exit has no effect while the program is evaluated.
            Operation::ApplyAction { kind, .. } if kind.is_resolving_spell_exit() => {}
            Operation::ApplyAction { kind, inputs, .. } => {
                result.actions.push(ActionInvocation {
                    kind: *kind,
                    integer_inputs: inputs
                        .iter()
                        .map(|input| match constants.get(&input.index) {
                            Some(DirectConstant::Integer(value)) => Some(*value),
                            _ => None,
                        })
                        .collect(),
                    boolean_inputs: inputs
                        .iter()
                        .map(|input| match constants.get(&input.index) {
                            Some(DirectConstant::Boolean(value)) => Some(*value),
                            _ => None,
                        })
                        .collect(),
                });
            }
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                let inherited = constants.clone();
                scopes.push((else_operations, inherited.clone()));
                scopes.push((then_operations, inherited));
            }
            Operation::ForEach { operations, .. }
            | Operation::Simultaneous { operations, .. }
            | Operation::ProposeZoneMoveThen { operations, .. } => {
                let inherited = constants.clone();
                scopes.push((operations, inherited));
            }
            _ => {}
        }
    }
    result
}

#[cfg(test)]
#[path = "program_invocations_tests.rs"]
mod tests;
