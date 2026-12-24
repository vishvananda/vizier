use super::{
    ActionKind, DurationKind, IntegerComparison, Operation, ProgramDecoder, QueryKind, RegionKind,
    Register, RulesTextErrorKind, SelectorKind,
};
use crate::ManaKind;

impl<'a> ProgramDecoder<'a> {
    pub(in crate::rules_text) fn duration(
        &self,
        register: Register,
    ) -> Result<DurationKind, RulesTextErrorKind> {
        self.core
            .duration(register)
            .map_err(|error| RulesTextErrorKind::InvalidProgramShape(error.0))
    }

    pub(in crate::rules_text) fn unique_action(
        &self,
        expected: ActionKind,
    ) -> Result<&'a [Register], RulesTextErrorKind> {
        self.core
            .unique_action(expected)
            .map_err(|error| RulesTextErrorKind::InvalidProgramShape(error.0))
    }

    pub(in crate::rules_text) fn require_validated_target(
        &self,
        target: Register,
    ) -> Result<(), RulesTextErrorKind> {
        self.core
            .require_validated_target(target)
            .map_err(|error| RulesTextErrorKind::InvalidProgramShape(error.0))
    }

    /// The one new-target action: its object is the object of an announced
    /// target, the controller chooses, and `rule` says what changes.
    pub(in crate::rules_text) fn require_retarget(
        &self,
        rule: crate::RetargetRule,
    ) -> Result<(), RulesTextErrorKind> {
        let shape = RulesTextErrorKind::InvalidProgramShape("one target-change action");
        let [object, chooser, operand] = self.unique_action(ActionKind::RetargetStackObject)?
        else {
            return Err(shape);
        };
        self.require_player_parameter(*chooser)?;
        if self.core.integers().get(operand) != Some(&rule.operand()) {
            return Err(shape);
        }
        let target = self.program.operations.iter().find_map(|operation| {
            if let Operation::Query {
                out,
                kind: QueryKind::TargetObject,
                inputs,
            } = operation
                && out == object
            {
                inputs.first().copied()
            } else {
                None
            }
        });
        self.require_validated_target(target.ok_or(shape)?)
    }

    pub(in crate::rules_text) fn require_player_parameter(
        &self,
        register: Register,
    ) -> Result<(), RulesTextErrorKind> {
        self.core
            .require_player_parameter(register)
            .map_err(|error| RulesTextErrorKind::InvalidProgramShape(error.0))
    }

    pub(in crate::rules_text) fn resolves_region(
        &self,
        register: Register,
        kind: RegionKind,
        owner: Option<Register>,
    ) -> bool {
        self.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ResolveRegion {
                    out,
                    kind: actual_kind,
                    owner: actual_owner,
                } if *out == register && *actual_kind == kind && *actual_owner == owner
            )
        })
    }

    pub(in crate::rules_text) fn resolves_target_controller(
        &self,
        player: Register,
        target: Register,
    ) -> bool {
        self.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::Query {
                    out,
                    kind: QueryKind::TargetController,
                    inputs,
                } if *out == player && inputs.as_slice() == [target]
            )
        })
    }

    pub(in crate::rules_text) fn boolean(
        &self,
        register: Register,
    ) -> Result<bool, RulesTextErrorKind> {
        self.core
            .boolean(register)
            .map_err(|error| RulesTextErrorKind::InvalidProgramShape(error.0))
    }

    pub(in crate::rules_text) fn integer(
        &self,
        register: Register,
    ) -> Result<i64, RulesTextErrorKind> {
        self.core
            .integer(register)
            .map_err(|error| RulesTextErrorKind::InvalidProgramShape(error.0))
    }

    pub(in crate::rules_text) fn require_selection(
        &self,
        register: Register,
        selector: SelectorKind,
    ) -> Result<(), RulesTextErrorKind> {
        self.program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::Select {
                        out,
                        selector: actual,
                        inputs,
                        ..
                    } if *out == register && *actual == selector && inputs.is_empty()
                )
            })
            .then_some(())
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "selected action input",
            ))
    }

    /// Reads the canonical integer operand the typed IR uses for a mana kind.
    pub(in crate::rules_text) fn mana_kind(
        &self,
        register: Register,
    ) -> Result<ManaKind, RulesTextErrorKind> {
        match self.integer(register)? {
            0 => Ok(ManaKind::White),
            1 => Ok(ManaKind::Blue),
            2 => Ok(ManaKind::Black),
            3 => Ok(ManaKind::Red),
            4 => Ok(ManaKind::Green),
            5 => Ok(ManaKind::Colorless),
            _ => Err(RulesTextErrorKind::InvalidProgramShape(
                "registered mana kind tag",
            )),
        }
    }

    pub(in crate::rules_text) fn greater_than_zero(
        &self,
        condition: Register,
        left: Register,
    ) -> bool {
        self.program.operations.iter().any(|operation| {
            matches!(operation,
                Operation::CompareInt {
                    out,
                    left: actual_left,
                    right,
                    comparison: IntegerComparison::GreaterThan,
                } if *out == condition
                    && *actual_left == left
                    && self.core.integers().get(right) == Some(&0))
        })
    }
}
