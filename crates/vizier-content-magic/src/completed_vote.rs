//! Public player sets read from a single completed vote (rule 701.38).
//! Each set has an independent existential test over that player's ballots.

use vizier_rules::{CaptureKind, CaptureSpec, Operation, Program, Register, ValueType};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    Shared,
    Different,
}

impl Comparison {
    pub const ALL: [Self; 2] = [Self::Shared, Self::Different];

    #[must_use]
    pub const fn from_same(same: bool) -> Self {
        if same { Self::Shared } else { Self::Different }
    }

    #[must_use]
    pub const fn capture(self) -> CaptureSpec {
        CaptureSpec {
            tag: match self {
                Self::Shared => 65_463,
                Self::Different => 65_464,
            },
            kind: CaptureKind::LastKnownReference,
            value_type: ValueType::PlayerSet,
        }
    }

    /// Each declared role has one player-set input, identified by its prelude.
    #[must_use]
    pub fn parameter(self, program: &Program) -> Option<Register> {
        let spec = self.capture();
        if !program.captures.contains(&spec) {
            return None;
        }
        let mut readers = program.operations.iter().filter_map(|operation| {
            if let Operation::Capture { capture_tag, value } = operation
                && *capture_tag == spec.tag
            {
                return Some(*value);
            }
            None
        });
        let input = readers.next()?;
        (readers.next().is_none()
            && input.value_type == ValueType::PlayerSet
            && program.parameters.contains(&input))
        .then_some(input)
    }
}

/// Deny these roles to unrelated abilities and reject missing or aliased inputs.
pub(crate) fn valid(
    ability: &crate::AbilityDefinition,
    catalog: &crate::DefinitionCatalog,
) -> bool {
    let observes = ability
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.event == crate::TriggerEventKind::FinishVoting);
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return !observes;
    };
    let uses = |role: Comparison| {
        program
            .captures
            .iter()
            .any(|spec| spec.tag == role.capture().tag)
    };
    if !observes {
        return !Comparison::ALL.into_iter().any(uses);
    }
    let [shared, different] = Comparison::ALL.map(|role| role.parameter(program));
    (shared.is_none() || shared != different)
        && Comparison::ALL
            .into_iter()
            .all(|role| uses(role) == role.parameter(program).is_some())
        && program.parameters.iter().all(|parameter| {
            parameter.value_type != ValueType::PlayerSet
                || [shared, different].contains(&Some(*parameter))
        })
}
