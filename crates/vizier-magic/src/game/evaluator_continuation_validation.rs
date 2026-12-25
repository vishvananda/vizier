use vizier_rules::{Operation, Program, VerificationReport};

use super::super::evaluate_zone_move;
use super::{Branch, Continuation, EvaluationError, Group, RuntimeValue, block_at, invalid_cursor};
use crate::state::EvaluationFrame;

impl Continuation {
    /// Checks owned execution positions against the already-verified pinned program.
    /// The checkpoint owner must also validate program identity, flow and revision.
    ///
    /// # Errors
    /// Returns an error for malformed positions, group or loop state, parameter
    /// types, capture declarations, or a work balance above the verified bound.
    pub fn validate_for_program(
        &self,
        program: &Program,
        report: VerificationReport,
    ) -> Result<(), EvaluationError> {
        if self.registers.values.len() > usize::from(u16::MAX) + 1
            || self.cursor.frames.len() > vizier_rules::MAXIMUM_OPERATION_DEPTH
            || usize::try_from(self.cursor.root_next)
                .map_or(true, |next| next > program.operations.len())
            || (self.cursor.complete && !self.cursor.frames.is_empty())
            || self.state.remaining_work > report.worst_case_work
        {
            return Err(invalid_cursor());
        }
        for parameter in &program.parameters {
            if self
                .registers
                .get(parameter.index)
                .is_none_or(|value| value.value_type() != parameter.value_type)
            {
                return Err(invalid_cursor());
            }
        }
        for index in &self.state.validated_targets {
            super::super::target_reference(&self.registers, *index)
                .map_err(|_| invalid_cursor())?;
        }
        for (tag, value) in &self.state.captures {
            if !program
                .captures
                .iter()
                .any(|capture| capture.tag == *tag && capture.value_type == value.value_type())
            {
                return Err(invalid_cursor());
            }
        }
        if self
            .state
            .invalid_captures
            .iter()
            .any(|tag| !program.captures.iter().any(|capture| capture.tag == *tag))
        {
            return Err(invalid_cursor());
        }
        let mut parent_path = &[][..];
        let mut parent_next = self.cursor.root_next;
        for frame in &self.cursor.frames {
            let Some((step, prefix)) = frame.path.split_last() else {
                return Err(invalid_cursor());
            };
            if prefix != parent_path || step.instruction.checked_add(1) != Some(parent_next) {
                return Err(invalid_cursor());
            }
            let parent = block_at(&program.operations, prefix)?;
            let operation = parent
                .get(usize::try_from(step.instruction).map_err(|_| invalid_cursor())?)
                .ok_or_else(invalid_cursor)?;
            let body = block_at(&program.operations, &frame.path)?;
            if usize::try_from(frame.next).map_or(true, |next| next > body.len()) {
                return Err(invalid_cursor());
            }
            self.validate_frame(frame, operation, step.branch)?;
            parent_path = &frame.path;
            parent_next = frame.next;
        }
        Ok(())
    }

    fn validate_frame(
        &self,
        frame: &EvaluationFrame,
        operation: &Operation,
        branch: Branch,
    ) -> Result<(), EvaluationError> {
        match (operation, branch, &frame.iteration, &frame.group) {
            (Operation::If { condition, .. }, Branch::Then | Branch::Else, None, None) => {
                if self.state.invalid_registers.contains(&condition.index)
                    || self.registers.get(condition.index)
                        != Some(&RuntimeValue::Bool(branch == Branch::Then))
                {
                    return Err(invalid_cursor());
                }
            }
            (
                Operation::ForEach { item, maximum, .. },
                Branch::Iteration,
                Some(iteration),
                None,
            ) => {
                let next = usize::try_from(iteration.next).map_err(|_| invalid_cursor())?;
                if iteration.item != item.index
                    || next == 0
                    || next > iteration.values.len()
                    || iteration.values.len() > usize::from(*maximum)
                    || iteration
                        .values
                        .iter()
                        .any(|value| value.value_type() != item.value_type)
                    || self.registers.get(item.index) != iteration.values.get(next - 1)
                {
                    return Err(invalid_cursor());
                }
            }
            (
                Operation::Simultaneous {
                    maximum,
                    operations,
                },
                Branch::Simultaneous,
                None,
                Some(Group::Simultaneous {
                    maximum: stored,
                    effects,
                }),
            ) => {
                let kind = vizier_rules::simultaneous_proposal_kind(operations)
                    .map(crate::state::SimultaneousProposalKind::Proposal)
                    .or_else(|| {
                        vizier_rules::simultaneous_loses_game(operations)
                            .then_some(crate::state::SimultaneousProposalKind::LoseGame)
                    });
                if maximum != stored
                    || effects.len() > usize::from(*maximum)
                    || kind.is_none()
                    || effects
                        .iter()
                        .any(|effect| effect.simultaneous_kind() != kind)
                {
                    return Err(invalid_cursor());
                }
            }
            (
                Operation::ProposeZoneMoveThen { inputs, .. },
                Branch::ZoneMoveThen,
                None,
                Some(Group::ZoneMoveThen { movement, effects }),
            ) => {
                if evaluate_zone_move(inputs, &self.registers).ok().as_ref() != Some(movement)
                    || effects.iter().any(|effect| {
                        matches!(
                            effect,
                            crate::state::EvaluatedProposal::Damage { .. }
                                | crate::state::EvaluatedProposal::DamageBatch { .. }
                        )
                    })
                {
                    return Err(invalid_cursor());
                }
            }
            _ => return Err(invalid_cursor()),
        }
        Ok(())
    }
}
